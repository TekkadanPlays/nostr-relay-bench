//! Domain-aware aesthetic mood presets (`DomainMood`) coordinating base palette,
//! default appearance, style profile (`Crisp` / `Glass` / `Tactile`), radius scale, and density.

use gpui::{px, Pixels};

use crate::spacing::DensityTier;

use super::{Appearance, BaseColor, StyleProfile, Theme};

/// High-level aesthetic & ergonomic preset tailored to an application archetype.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DomainMood {
    #[default]
    Workstation,
    CinemaStage,
    Editorial,
    FinanceTerminal,
    StudioCanvas,
}

impl DomainMood {
    pub const ALL: [DomainMood; 5] = [
        DomainMood::Workstation,
        DomainMood::CinemaStage,
        DomainMood::Editorial,
        DomainMood::FinanceTerminal,
        DomainMood::StudioCanvas,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Workstation => "Workstation",
            Self::CinemaStage => "Cinema Stage",
            Self::Editorial => "Editorial",
            Self::FinanceTerminal => "Finance Terminal",
            Self::StudioCanvas => "Studio Canvas",
        }
    }

    pub const fn default_appearance(self) -> Appearance {
        match self {
            Self::Editorial => Appearance::Light,
            Self::Workstation | Self::CinemaStage | Self::FinanceTerminal | Self::StudioCanvas => {
                Appearance::Dark
            }
        }
    }

    pub const fn base_color(self) -> BaseColor {
        match self {
            Self::Workstation => BaseColor::Zinc,
            Self::CinemaStage => BaseColor::Neutral,
            Self::Editorial => BaseColor::Stone,
            Self::FinanceTerminal => BaseColor::Slate,
            Self::StudioCanvas => BaseColor::Catppuccin,
        }
    }

    pub const fn style_profile(self) -> StyleProfile {
        match self {
            Self::CinemaStage => StyleProfile::Glass,
            Self::StudioCanvas => StyleProfile::Tactile,
            Self::Workstation | Self::Editorial | Self::FinanceTerminal => StyleProfile::Crisp,
        }
    }

    pub fn radius_px(self) -> Pixels {
        match self {
            Self::FinanceTerminal => px(4.0),
            Self::Workstation => px(8.0),
            Self::Editorial => px(10.0),
            Self::CinemaStage | Self::StudioCanvas => px(12.0),
        }
    }

    pub const fn recommended_density(self) -> DensityTier {
        match self {
            Self::FinanceTerminal | Self::Workstation => DensityTier::Compact,
            Self::Editorial => DensityTier::Comfortable,
            Self::CinemaStage | Self::StudioCanvas => DensityTier::Default,
        }
    }

    pub fn to_theme(self, appearance: Appearance) -> Theme {
        Theme::new(self.base_color(), appearance)
            .with_profile(self.style_profile())
            .with_radius(self.radius_px())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::wcag_contrast;

    #[test]
    fn all_domain_moods_preserve_wcag_aa_contrast_across_light_and_dark() {
        for mood in DomainMood::ALL {
            for appearance in [Appearance::Light, Appearance::Dark] {
                let t = mood.to_theme(appearance);
                let body = wcag_contrast(t.foreground, t.background);
                let pop = wcag_contrast(t.popover_foreground, t.popover);
                assert!(
                    body >= 4.5,
                    "{:?} {:?} body contrast too low: {body}",
                    mood,
                    appearance
                );
                assert!(
                    pop >= 4.5,
                    "{:?} {:?} popover contrast too low: {pop}",
                    mood,
                    appearance
                );
            }
        }
    }
}
