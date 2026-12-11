// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Buffers.Binary;

namespace Lightsmith.Client;

/// <summary>
/// Length-prefixed framing, mirroring <c>crates/lightsmith-proto/src/frame.rs</c>: a u32 little-endian
/// length followed by that many bytes of UTF-8 JSON. Empty frames and frames over 1 MiB are rejected.
/// </summary>
public static class Framing
{
    /// <summary>Maximum payload size in bytes (1 MiB).</summary>
    public const int MaxFrame = 1024 * 1024;

    /// <summary>Write one frame. The caller serializes concurrent writers.</summary>
    public static async Task WriteFrameAsync(Stream stream, ReadOnlyMemory<byte> payload, CancellationToken ct)
    {
        if (payload.Length == 0)
        {
            throw new LightsmithException(ErrorCodes.InvalidParams, "frame payload cannot be empty", "empty_frame");
        }
        if (payload.Length > MaxFrame)
        {
            throw new LightsmithException(ErrorCodes.InvalidParams,
                $"frame length {payload.Length} exceeds maximum of {MaxFrame} bytes", ErrorReasons.FrameTooLarge);
        }
        var buf = new byte[4 + payload.Length];
        BinaryPrimitives.WriteUInt32LittleEndian(buf, (uint)payload.Length);
        payload.CopyTo(buf.AsMemory(4));
        await stream.WriteAsync(buf, ct).ConfigureAwait(false);
        await stream.FlushAsync(ct).ConfigureAwait(false);
    }

    /// <summary>Read one frame, or <c>null</c> on a clean end of stream before a header.</summary>
    public static async Task<byte[]?> ReadFrameAsync(Stream stream, CancellationToken ct)
    {
        var header = new byte[4];
        if (!await ReadExactAsync(stream, header, allowEof: true, ct).ConfigureAwait(false))
        {
            return null;
        }
        var len = BinaryPrimitives.ReadUInt32LittleEndian(header);
        if (len == 0)
        {
            throw new LightsmithException(ErrorCodes.InvalidParams, "frame payload cannot be empty", "empty_frame");
        }
        if (len > MaxFrame)
        {
            throw new LightsmithException(ErrorCodes.Internal,
                $"frame length {len} exceeds maximum of {MaxFrame} bytes", ErrorReasons.FrameTooLarge);
        }
        var payload = new byte[len];
        await ReadExactAsync(stream, payload, allowEof: false, ct).ConfigureAwait(false);
        return payload;
    }

    private static async Task<bool> ReadExactAsync(Stream stream, byte[] buf, bool allowEof, CancellationToken ct)
    {
        var read = 0;
        while (read < buf.Length)
        {
            var n = await stream.ReadAsync(buf.AsMemory(read), ct).ConfigureAwait(false);
            if (n == 0)
            {
                if (read == 0 && allowEof)
                {
                    return false;
                }
                throw new EndOfStreamException("the connection closed in the middle of a frame");
            }
            read += n;
        }
        return true;
    }
}
