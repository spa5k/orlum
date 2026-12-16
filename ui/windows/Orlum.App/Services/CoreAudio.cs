// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Runtime.InteropServices;

namespace Orlum.App.Services;

/// <summary>
/// The part of Windows' Core Audio API (<c>mmdeviceapi.h</c>, <c>endpointvolume.h</c>) that <see cref="WindowsMicrophones"/>
/// uses. Methods that nobody calls are declared only to keep the order of the interface. Call it from thread-pool
/// threads only: these objects can't be handed to the UI thread.
/// </summary>
internal static class CoreAudio
{
    public const int Capture = 1;
    public const uint Active = 1;

    /// <summary><c>CLSCTX_ALL</c>.</summary>
    public const uint AnyContext = 23;

    public static readonly PropertyKey FriendlyName = new(new("a45c254e-df1c-4efd-8020-67d146a850e0"), 14);
    public static readonly PropertyKey FormFactor = new(new("1da5d803-d492-4edd-8c23-e0c0ffee7f0e"), 0);
    public static readonly PropertyKey ContainerId = new(new("8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c"), 2);

    /// <summary>The device behind an endpoint, as <c>{1}.&lt;instance id&gt;</c> (Windows gives it no public name).</summary>
    public static readonly PropertyKey HardwareId = new(new("b3f8fa53-0004-438e-9003-51a46e139bfc"), 2);

    public static IMMDeviceEnumerator CreateEnumerator() => (IMMDeviceEnumerator)new MMDeviceEnumerator();

    /// <summary>A property as a string, number or <see cref="Guid"/>; null when it is missing or of another type.</summary>
    public static object? Read(IPropertyStore store, PropertyKey key)
    {
        if (store.GetValue(in key, out var value) < 0)
        {
            return null;
        }
        try
        {
            return value.Type switch
            {
                19 => (uint)value.Pointer, // VT_UI4
                31 => Marshal.PtrToStringUni(value.Pointer), // VT_LPWSTR
                72 => Marshal.PtrToStructure<Guid>(value.Pointer), // VT_CLSID
                _ => null,
            };
        }
        finally
        {
            _ = PropVariantClear(ref value);
        }
    }

    [DllImport("ole32.dll")]
    private static extern int PropVariantClear(ref PropVariant value);

    [StructLayout(LayoutKind.Sequential)]
    public readonly struct PropertyKey(Guid format, uint id)
    {
        public readonly Guid Format = format;
        public readonly uint Id = id;
    }

    [StructLayout(LayoutKind.Explicit, Size = 24)]
    public struct PropVariant
    {
        [FieldOffset(0)]
        public ushort Type;

        [FieldOffset(8)]
        public nint Pointer;
    }

    /// <summary><c>AUDIO_VOLUME_NOTIFICATION_DATA</c> without the channels at its end.</summary>
    [StructLayout(LayoutKind.Sequential)]
    public struct VolumeChange
    {
        public Guid Context;
        public int Muted;
        public float Volume;
    }

    [ComImport]
    [Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
    private class MMDeviceEnumerator;

    [ComImport]
    [Guid("A95664D2-9614-4F35-A746-DE8DB63617E6")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IMMDeviceEnumerator
    {
        IMMDeviceCollection EnumAudioEndpoints(int flow, uint stateMask);
        IMMDevice GetDefaultAudioEndpoint(int flow, int role);
        IMMDevice GetDevice([MarshalAs(UnmanagedType.LPWStr)] string id);
        void RegisterEndpointNotificationCallback(IMMNotificationClient client);
    }

    [ComImport]
    [Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IMMDeviceCollection
    {
        uint GetCount();
        IMMDevice Item(uint index);
    }

    [ComImport]
    [Guid("D666063F-1587-4E43-81F1-B948E807363F")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IMMDevice
    {
        [return: MarshalAs(UnmanagedType.IUnknown)]
        object Activate(in Guid iid, uint context, nint parameters);
        IPropertyStore OpenPropertyStore(uint access);
        [return: MarshalAs(UnmanagedType.LPWStr)]
        string GetId();
    }

    [ComImport]
    [Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IPropertyStore
    {
        uint GetCount();
        PropertyKey GetAt(uint index);
        [PreserveSig]
        int GetValue(in PropertyKey key, out PropVariant value);
    }

    [ComImport]
    [Guid("7991EEC9-7E89-4D85-8390-6C703CEC60C0")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IMMNotificationClient
    {
        void OnDeviceStateChanged([MarshalAs(UnmanagedType.LPWStr)] string id, uint state);
        void OnDeviceAdded([MarshalAs(UnmanagedType.LPWStr)] string id);
        void OnDeviceRemoved([MarshalAs(UnmanagedType.LPWStr)] string id);
        void OnDefaultDeviceChanged(int flow, int role, [MarshalAs(UnmanagedType.LPWStr)] string? id);
        void OnPropertyValueChanged([MarshalAs(UnmanagedType.LPWStr)] string id, PropertyKey key);
    }

    [ComImport]
    [Guid("5CDF2C82-841E-4546-9722-0CF74078229A")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IAudioEndpointVolume
    {
        void RegisterControlChangeNotify(IAudioEndpointVolumeCallback callback);
        void UnregisterControlChangeNotify(IAudioEndpointVolumeCallback callback);
        uint GetChannelCount();
        void SetMasterVolumeLevel(float decibels, in Guid context);
        void SetMasterVolumeLevelScalar(float level, in Guid context);
        float GetMasterVolumeLevel();
        float GetMasterVolumeLevelScalar();
        void SetChannelVolumeLevel(uint channel, float decibels, in Guid context);
        void SetChannelVolumeLevelScalar(uint channel, float level, in Guid context);
        float GetChannelVolumeLevel(uint channel);
        float GetChannelVolumeLevelScalar(uint channel);
        void SetMute([MarshalAs(UnmanagedType.Bool)] bool mute, in Guid context);
        [return: MarshalAs(UnmanagedType.Bool)]
        bool GetMute();
    }

    [ComImport]
    [Guid("657804FA-D6AD-4496-8A60-352752AF4F89")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IAudioEndpointVolumeCallback
    {
        void OnNotify(nint data);
    }
}
