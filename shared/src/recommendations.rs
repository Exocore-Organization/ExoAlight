//! Context-aware effect suggestions and lightweight per-target usage habits.
//! Reimplemented from the reference recommendation rules and media sampling.

use crate::effects::EffectDefinition;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum EffectTargetKind {
    #[default]
    Photo,
    Video,
    Text,
    Shape,
    Group,
    Model,
}

impl EffectTargetKind {
    fn key(self) -> &'static str {
        match self {
            Self::Photo => "Photo",
            Self::Video => "Video",
            Self::Text => "Text",
            Self::Shape => "Shape",
            Self::Group => "Group",
            Self::Model => "Model",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "Photo" => Self::Photo,
            "Video" => Self::Video,
            "Text" => Self::Text,
            "Shape" => Self::Shape,
            "Group" => Self::Group,
            "Model" => Self::Model,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScreenColor {
    Green,
    Blue,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MediaLook {
    pub screen: Option<ScreenColor>,
    pub dark: bool,
    pub cutout: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectRecommendationTarget {
    pub kind: EffectTargetKind,
    pub animated: bool,
    pub effects: HashSet<String>,
    pub hidden_effects: HashSet<String>,
    pub look: MediaLook,
    pub short: bool,
    pub beats: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectUse {
    pub weight: f64,
    pub last: i64,
    pub skipped: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectHabits {
    pub uses: HashMap<EffectTargetKind, HashMap<String, EffectUse>>,
}

const HALF_LIFE_MS: f64 = 30.0 * 24.0 * 60.0 * 60.0 * 1000.0;
const MAX_SKIPS: u8 = 5;

impl EffectHabits {
    fn faded(use_: EffectUse, now: i64) -> f64 {
        use_.weight * 0.5_f64.powf(now.saturating_sub(use_.last).max(0) as f64 / HALF_LIFE_MS)
    }

    pub fn strength(&self, kind: EffectTargetKind, id: &str, now: i64) -> f64 {
        self.uses
            .get(&kind)
            .and_then(|items| items.get(id))
            .map(|item| Self::faded(*item, now) / (1.0 + 0.6 * f64::from(item.skipped)))
            .unwrap_or(0.0)
    }

    pub fn used(&self, kinds: &[EffectTargetKind], id: &str, now: i64) -> Self {
        let mut next = self.clone();
        for kind in kinds.iter().copied().collect::<HashSet<_>>() {
            let items = next.uses.entry(kind).or_default();
            let weight = items
                .get(id)
                .map(|item| Self::faded(*item, now))
                .unwrap_or(0.0)
                + 1.0;
            items.insert(
                id.to_owned(),
                EffectUse {
                    weight,
                    last: now,
                    skipped: 0,
                },
            );
            trim_habits(items);
        }
        next
    }

    pub fn ignored(&self, kinds: &[EffectTargetKind], ids: &[String]) -> Self {
        let mut next = self.clone();
        for kind in kinds.iter().copied().collect::<HashSet<_>>() {
            if let Some(items) = next.uses.get_mut(&kind) {
                for id in ids {
                    if let Some(item) = items.get_mut(id) {
                        item.skipped = item.skipped.saturating_add(1).min(MAX_SKIPS);
                    }
                }
            }
        }
        next
    }

    pub fn encode(&self) -> String {
        let mut root = serde_json::Map::new();
        for (kind, uses) in &self.uses {
            let mut entries = serde_json::Map::new();
            for (id, item) in uses {
                entries.insert(id.clone(), json!([item.weight, item.last, item.skipped]));
            }
            root.insert(kind.key().to_owned(), Value::Object(entries));
        }
        Value::Object(root).to_string()
    }

    pub fn decode(text: Option<&str>) -> Self {
        let Some(root) = text
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v.as_object().cloned())
        else {
            return Self::default();
        };
        let mut uses = HashMap::new();
        for (kind_key, entries) in root {
            let Some(kind) = EffectTargetKind::from_key(&kind_key) else {
                continue;
            };
            let Some(entries) = entries.as_object() else {
                continue;
            };
            let mut valid = HashMap::new();
            for (id, value) in entries {
                let Some(values) = value.as_array() else {
                    continue;
                };
                let Some(weight) = values
                    .first()
                    .and_then(Value::as_f64)
                    .filter(|v| v.is_finite() && *v > 0.0)
                else {
                    continue;
                };
                let last = values.get(1).and_then(Value::as_i64).unwrap_or(0);
                let skipped = values
                    .get(2)
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    .clamp(0, i64::from(MAX_SKIPS)) as u8;
                valid.insert(
                    id.clone(),
                    EffectUse {
                        weight,
                        last,
                        skipped,
                    },
                );
            }
            trim_habits(&mut valid);
            uses.insert(kind, valid);
        }
        Self { uses }
    }
}

fn trim_habits(items: &mut HashMap<String, EffectUse>) {
    if items.len() <= 40 {
        return;
    }
    let mut sorted: Vec<_> = items
        .iter()
        .map(|(id, value)| (id.clone(), value.last))
        .collect();
    sorted.sort_by_key(|a| std::cmp::Reverse(a.1));
    let keep: HashSet<_> = sorted.into_iter().take(40).map(|(id, _)| id).collect();
    items.retain(|id, _| keep.contains(id));
}

#[derive(Clone, Copy)]
struct Rule {
    key: &'static str,
    preferred: &'static [EffectTargetKind],
    family: Option<&'static str>,
    needs: Need,
    boost: Boost,
    alongside: &'static [&'static str],
}

#[derive(Clone, Copy)]
enum Need {
    Any,
    Motion,
    Screen,
    Beats,
    Cutout,
    ShortOnly,
    ShortOrBeat,
}
#[derive(Clone, Copy)]
enum Boost {
    None,
    Fixed(i32),
    IfDark,
}
use EffectTargetKind::{Group as G, Model as M, Photo as P, Shape as S, Text as T, Video as V};
const PV: &[EffectTargetKind] = &[P, V];
const FOOTAGE_GROUPS: &[EffectTargetKind] = &[P, V, G];
const ART: &[EffectTargetKind] = &[T, S];
const RULES: &[Rule] = &[
    Rule {
        key: "directionalblur",
        preferred: &[P, V, G, S],
        family: None,
        needs: Need::Motion,
        boost: Boost::None,
        alongside: &[
            "absent.oscillate",
            "absent.swing",
            "absent.autoshake",
            "absent.movealongpath",
        ],
    },
    Rule {
        key: "chromakey",
        preferred: PV,
        family: None,
        needs: Need::Screen,
        boost: Boost::Fixed(10),
        alongside: &[],
    },
    Rule {
        key: "beatshake",
        preferred: &[P, V, G, T, S],
        family: Some("beat"),
        needs: Need::Beats,
        boost: Boost::Fixed(7),
        alongside: &[],
    },
    Rule {
        key: "beatzoom",
        preferred: FOOTAGE_GROUPS,
        family: Some("beat"),
        needs: Need::Beats,
        boost: Boost::Fixed(6),
        alongside: &[],
    },
    Rule {
        key: "beatflash",
        preferred: PV,
        family: Some("beat"),
        needs: Need::Beats,
        boost: Boost::Fixed(5),
        alongside: &[],
    },
    Rule {
        key: "dropshadow",
        preferred: &[P],
        family: None,
        needs: Need::Cutout,
        boost: Boost::Fixed(6),
        alongside: &[],
    },
    Rule {
        key: "textshake",
        preferred: &[T],
        family: Some("shake"),
        needs: Need::ShortOrBeat,
        boost: Boost::Fixed(5),
        alongside: &[],
    },
    Rule {
        key: "autoshake",
        preferred: &[P, V, G, T, S],
        family: Some("shake"),
        needs: Need::ShortOnly,
        boost: Boost::Fixed(4),
        alongside: &[],
    },
    Rule {
        key: "exposure",
        preferred: &[P, V, G, M],
        family: None,
        needs: Need::Any,
        boost: Boost::IfDark,
        alongside: &["absent.vignette"],
    },
    Rule {
        key: "sharpen",
        preferred: PV,
        family: Some("detail"),
        needs: Need::Any,
        boost: Boost::None,
        alongside: &["absent.exposure"],
    },
    Rule {
        key: "vignette",
        preferred: &[P, V, G, M],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &["absent.exposure"],
    },
    Rule {
        key: "glow",
        preferred: ART,
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &["absent.texttransform", "absent.textprogress"],
    },
    Rule {
        key: "texttransform",
        preferred: &[T],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "pulseopacity",
        preferred: ART,
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "huesaturation",
        preferred: &[P, V, S],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "brightnesscontrast",
        preferred: FOOTAGE_GROUPS,
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "temperature",
        preferred: PV,
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "colorbalance",
        preferred: PV,
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "softglow",
        preferred: &[T, S, G],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "textprogress",
        preferred: &[T],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "feather",
        preferred: &[S],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "pulsesize",
        preferred: ART,
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "oscillate",
        preferred: &[S, G],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "swing",
        preferred: &[S, G],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "blur",
        preferred: &[G],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
    Rule {
        key: "tiles",
        preferred: &[S],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &["absent.directionalblur"],
    },
    Rule {
        key: "solid",
        preferred: &[S],
        family: None,
        needs: Need::Any,
        boost: Boost::None,
        alongside: &[],
    },
];

struct Ranked<'a> {
    effect: &'a EffectDefinition,
    family: String,
    score: f64,
    habit: f64,
    fits: bool,
}

pub fn recommended_effects<'a>(
    definitions: &'a [EffectDefinition],
    targets: &[EffectRecommendationTarget],
    recent: &[String],
    favourites: &HashSet<String>,
    habits: &EffectHabits,
    now: i64,
) -> Vec<&'a EffectDefinition> {
    if targets.is_empty() {
        return vec![];
    }
    let available: HashMap<_, _> = definitions
        .iter()
        .filter(|e| e.available() && e.shortcut.is_none())
        .map(|e| (e.id.as_str(), e))
        .collect();
    let applied: HashSet<_> = targets
        .iter()
        .flat_map(|t| t.effects.iter().chain(t.hidden_effects.iter()).cloned())
        .collect();
    let all_text = targets.iter().all(|t| t.kind == T);
    let animated = targets.iter().all(|t| {
        t.animated
            || t.effects.iter().any(|e| {
                matches!(
                    e.as_str(),
                    "absent.oscillate"
                        | "absent.swing"
                        | "absent.autoshake"
                        | "absent.movealongpath"
                )
            })
    });
    let recent: HashSet<_> = recent.iter().take(8).map(String::as_str).collect();
    let habit_score = |id: &str| {
        let h = targets
            .iter()
            .map(|t| habits.strength(t.kind, id, now))
            .sum::<f64>()
            / targets.len() as f64;
        if h < 0.05 {
            0.0
        } else {
            (2.5 * (1.0 + h).ln()).min(7.0)
        }
    };
    let extra = |id: &str| (favourites.contains(id) as u8 + recent.contains(id) as u8) as f64;
    let allowed =
        |e: &EffectDefinition| !applied.contains(&e.id) && (e.category != "text" || all_text);
    let needs = |rule: Need, t: &EffectRecommendationTarget| match rule {
        Need::Any => true,
        Need::Motion => animated,
        Need::Screen => t.look.screen.is_some(),
        Need::Beats => t.beats,
        Need::Cutout => t.look.cutout,
        Need::ShortOnly => t.short,
        Need::ShortOrBeat => t.short || t.beats,
    };
    let mut ruled = Vec::new();
    for rule in RULES {
        let Some(effect) = available
            .get(format!("absent.{}", rule.key).as_str())
            .copied()
        else {
            continue;
        };
        if !allowed(effect)
            || (matches!(rule.needs, Need::Motion) && !animated)
            || !targets.iter().all(|t| needs(rule.needs, t))
        {
            continue;
        }
        let context = if targets.iter().all(|t| rule.preferred.contains(&t.kind)) {
            4.0
        } else {
            0.0
        };
        let pairing = if !rule.alongside.is_empty()
            && targets.iter().all(|t| {
                t.effects
                    .iter()
                    .any(|id| rule.alongside.contains(&id.as_str()))
            }) {
            2.0
        } else {
            0.0
        };
        let learned = habit_score(&effect.id);
        let boost = match rule.boost {
            Boost::None => 0,
            Boost::Fixed(v) => v,
            Boost::IfDark => {
                if targets.iter().all(|t| t.look.dark) {
                    5
                } else {
                    0
                }
            }
        } as f64;
        ruled.push(Ranked {
            effect,
            family: rule.family.unwrap_or(&effect.category).to_owned(),
            score: context + pairing + extra(&effect.id) + boost + learned,
            habit: learned,
            fits: true,
        });
    }
    let ruled_ids: HashSet<_> = ruled.iter().map(|r| r.effect.id.as_str()).collect();
    let mut learned_only = Vec::new();
    let mut learned_ids = HashSet::new();
    for target in targets {
        if let Some(uses) = habits.uses.get(&target.kind) {
            for id in uses.keys() {
                if !learned_ids.insert(id.as_str()) {
                    continue;
                }
                let Some(effect) = available.get(id.as_str()).copied() else {
                    continue;
                };
                if ruled_ids.contains(effect.id.as_str()) || !allowed(effect) {
                    continue;
                }
                let learned = habit_score(id);
                if learned <= 0.0 {
                    continue;
                }
                learned_only.push(Ranked {
                    effect,
                    family: effect.category.clone(),
                    score: learned + extra(id),
                    habit: learned,
                    fits: false,
                });
            }
        }
    }
    learned_only.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut ranked = ruled;
    ranked.extend(learned_only);
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut picks: Vec<usize> = Vec::new();
    let mut take = |indices: Vec<usize>, diverse: bool| {
        for i in indices {
            if picks.len() >= 3 {
                break;
            }
            if picks.contains(&i) {
                continue;
            }
            if diverse && picks.iter().any(|j| ranked[*j].family == ranked[i].family) {
                continue;
            }
            picks.push(i);
        }
    };
    take(
        ranked
            .iter()
            .enumerate()
            .filter(|(_, r)| r.habit >= 2.5)
            .take(2)
            .map(|(i, _)| i)
            .collect(),
        false,
    );
    take(
        ranked
            .iter()
            .enumerate()
            .filter(|(_, r)| r.fits)
            .map(|(i, _)| i)
            .collect(),
        true,
    );
    take((0..ranked.len()).collect(), true);
    take((0..ranked.len()).collect(), false);
    picks.into_iter().map(|i| ranked[i].effect).collect()
}

pub fn media_look(pixels: &[u32], width: usize, height: usize) -> MediaLook {
    if width == 0 || height == 0 || width.checked_mul(height).map_or(true, |n| pixels.len() < n) {
        return MediaLook::default();
    }
    let band = (width.min(height) / 5).max(1);
    let mut edge = [0usize; 2];
    let mut green = [0usize; 2];
    let mut blue = [0usize; 2];
    let mut clear = 0usize;
    let mut luma = 0.0f64;
    for y in 0..height {
        for x in 0..width {
            let c = pixels[y * width + x];
            if c >> 24 < 16 {
                clear += 1;
                continue;
            }
            let r = ((c >> 16) & 255) as f32 / 255.0;
            let g = ((c >> 8) & 255) as f32 / 255.0;
            let b = (c & 255) as f32 / 255.0;
            luma += 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b);
            if x >= band && x < width - band && y >= band && y < height - band {
                continue;
            }
            let half = usize::from(y >= height / 2);
            edge[half] += 1;
            let max = r.max(g).max(b);
            if max < 0.2 || (max - r.min(g).min(b)) / max < 0.45 {
                continue;
            }
            if g == max && g - r.max(b) > 0.2 {
                green[half] += 1
            } else if b == max && b - r.max(g) > 0.25 {
                blue[half] += 1
            }
        }
    }
    let covers = |counts: [usize; 2], share: f32| {
        (0..2).all(|i| edge[i] > 0 && counts[i] as f32 >= edge[i] as f32 * share)
    };
    let screen = if covers(green, 0.4) {
        Some(ScreenColor::Green)
    } else if covers(blue, 0.5) {
        Some(ScreenColor::Blue)
    } else {
        None
    };
    let opaque = width * height - clear;
    MediaLook {
        screen,
        dark: opaque > 0 && luma / (opaque as f64) < 0.22,
        cutout: (clear as f64) >= (width as f64) * (height as f64) * 0.08,
    }
}

pub fn screen_from_name(uri: &str) -> Option<ScreenColor> {
    let name = uri
        .rsplit('/')
        .next()
        .unwrap_or(uri)
        .to_lowercase()
        .chars()
        .filter(char::is_ascii_lowercase)
        .collect::<String>();
    if name.contains("greenscreen") || name.contains("chromakey") {
        Some(ScreenColor::Green)
    } else if name.contains("bluescreen") {
        Some(ScreenColor::Blue)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn definition(id: &str, category: &str) -> EffectDefinition {
        EffectDefinition::parse(json!({"id":id,"category":category,"native":true,"params":[]}))
            .unwrap()
    }
    #[test]
    fn habit_encoding_fades_and_caps_skip_cost() {
        let habits = EffectHabits::default().used(&[EffectTargetKind::Photo], "absent.glow", 100);
        let decoded = EffectHabits::decode(Some(&habits.encode()));
        assert!((decoded.strength(EffectTargetKind::Photo, "absent.glow", 100) - 1.0).abs() < 1e-9);
        assert!(
            decoded.strength(
                EffectTargetKind::Photo,
                "absent.glow",
                100 + HALF_LIFE_MS as i64
            ) < 1.0
        );
    }
    #[test]
    fn detects_green_screen_and_filename_hints() {
        let pixels = vec![0xff00ff00; 100];
        assert_eq!(media_look(&pixels, 10, 10).screen, Some(ScreenColor::Green));
        assert_eq!(
            screen_from_name("clips/greenScreen_take.mp4"),
            Some(ScreenColor::Green)
        );
    }
    #[test]
    fn empty_targets_do_not_recommend() {
        assert!(
            recommended_effects(&[], &[], &[], &HashSet::new(), &EffectHabits::default(), 0)
                .is_empty()
        );
    }

    #[test]
    fn recommends_contextual_keying_and_excludes_applied_effects() {
        let effects = [
            definition("chromakey", "key"),
            definition("brightnesscontrast", "color"),
        ];
        let target = EffectRecommendationTarget {
            kind: EffectTargetKind::Photo,
            look: MediaLook {
                screen: Some(ScreenColor::Green),
                ..MediaLook::default()
            },
            ..EffectRecommendationTarget::default()
        };
        let picks = recommended_effects(
            &effects,
            std::slice::from_ref(&target),
            &[],
            &HashSet::new(),
            &EffectHabits::default(),
            0,
        );
        assert_eq!(
            picks.first().map(|effect| effect.key.as_str()),
            Some("chromakey")
        );
        let mut applied = target;
        applied.effects.insert("absent.chromakey".into());
        let picks = recommended_effects(
            &effects,
            &[applied],
            &[],
            &HashSet::new(),
            &EffectHabits::default(),
            0,
        );
        assert!(picks.iter().all(|effect| effect.key != "chromakey"));
    }
}
