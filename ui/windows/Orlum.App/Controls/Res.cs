// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

namespace Orlum.App.Controls;

/// <summary>
/// Keys of the app's XAML resources (<c>Styles/Theme.xaml</c>, <c>Styles/Controls.xaml</c>), for code that looks them
/// up: <c>UiFactory.S(Res.TextStyle.Caption)</c>, <c>ThemeBrushes.Bind(element, property, Res.Brush.Card)</c>. XAML
/// uses the same names (<c>{ThemeResource OrlumCardBrush}</c>). Keep the two in step.
/// </summary>
internal static class Res
{
    /// <summary>Theme brushes (<c>{ThemeResource Orlum…Brush}</c>), resolved per theme by <see cref="ThemeBrushes"/>.</summary>
    internal static class Brush
    {
        public const string Accent = "OrlumAccentBrush";
        public const string AccentSoft = "OrlumAccentSoftBrush";
        public const string AccentText = "OrlumAccentTextBrush";
        public const string Bad = "OrlumBadBrush";
        public const string Card = "OrlumCardBrush";
        public const string CardStroke = "OrlumCardStrokeBrush";
        public const string Divider = "OrlumDividerBrush";
        public const string Good = "OrlumGoodBrush";
        public const string Hover = "OrlumHoverBrush";
        public const string Inset = "OrlumInsetBrush";
        public const string Leader = "OrlumLeaderBrush";
        public const string LedStroke = "OrlumLedStrokeBrush";
        public const string Neutral = "OrlumNeutralBrush";
        public const string OnAccent = "OrlumOnAccentBrush";
        public const string Raised = "OrlumRaisedBrush";
        public const string Solid = "OrlumSolidBrush";
        public const string TextPrimary = "OrlumTextPrimaryBrush";
        public const string TextSecondary = "OrlumTextSecondaryBrush";
        public const string TextTertiary = "OrlumTextTertiaryBrush";
        public const string Warn = "OrlumWarnBrush";
        public const string Well = "OrlumWellBrush";
    }

    /// <summary>Theme colours.</summary>
    internal static class Color
    {
        public const string LedOff = "OrlumLedOffColor";
    }

    /// <summary>Text styles for <see cref="Microsoft.UI.Xaml.Controls.TextBlock"/>.</summary>
    internal static class TextStyle
    {
        public const string BigNumber = "OrlumBigNumberTextStyle";
        public const string BodyStrong = "OrlumBodyStrongTextStyle";
        public const string Body = "OrlumBodyTextStyle";
        public const string Caption = "OrlumCaptionTextStyle";
        public const string Label = "OrlumLabelTextStyle";
        public const string PageTitle = "OrlumPageTitleTextStyle";
        public const string SectionTitle = "OrlumSectionTitleTextStyle";
        public const string Small = "OrlumSmallTextStyle";
    }

    /// <summary>Item and control styles.</summary>
    internal static class Style
    {
        public const string DeviceArtLabel = "OrlumDeviceArtLabelStyle";
        public const string GalleryTileItem = "OrlumGalleryTileItemStyle";
        public const string SceneTileItem = "OrlumSceneTileItemStyle";
        public const string SettingsGroupCardItem = "OrlumSettingsGroupCardItemStyle";
    }

    /// <summary>Font families.</summary>
    internal static class Font
    {
        public const string Display = "OrlumDisplayFontFamily";
    }

    /// <summary>Corner radii, paddings, margins and widths.</summary>
    internal static class Layout
    {
        public const string CardCornerRadius = "OrlumCardCornerRadius";
        public const string CardPadding = "OrlumCardPadding";
        public const string PageContentMaxWidth = "OrlumPageContentMaxWidth";
        public const string PagePadding = "OrlumPagePadding";
        public const string SectionHeaderMargin = "OrlumSectionHeaderMargin";
    }
}
