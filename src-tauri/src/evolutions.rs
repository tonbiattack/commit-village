//! Building evolutions: at level 3 and level 6 a building can specialise.
//!
//! Each kind (home / workshop / shop / arcade) offers two branches per tier.
//! The cheap branch is a steady bonus; the expensive branch pays more but
//! costs roughly twice as much, so the choice is about gold today versus
//! production later. Bonuses stack additively across tiers and are applied per
//! building on top of its level, so an evolved village earns more without
//! changing levels, thresholds or rewards.

pub struct Branch {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub cost: i64,
    pub bonus_percent: i64,
}

pub struct Path {
    pub tier: i64,
    pub required_level: i64,
    pub branches: [Branch; 2],
}

pub struct KindPaths {
    pub kind: &'static str,
    pub paths: [Path; 2],
}

pub const KINDS: &[KindPaths] = &[
    KindPaths {
        kind: "home",
        paths: [
            Path {
                tier: 1,
                required_level: 3,
                branches: [
                    Branch {
                        id: "rowhouse",
                        name: "長屋",
                        description: "手頃な増築。生産 +5%",
                        cost: 400,
                        bonus_percent: 5,
                    },
                    Branch {
                        id: "villa",
                        name: "別荘",
                        description: "庭付きの住まい。生産 +9%",
                        cost: 800,
                        bonus_percent: 9,
                    },
                ],
            },
            Path {
                tier: 2,
                required_level: 6,
                branches: [
                    Branch {
                        id: "machiya",
                        name: "町家",
                        description: "軒を連ねる町並み。生産 +12%",
                        cost: 1400,
                        bonus_percent: 12,
                    },
                    Branch {
                        id: "mansion",
                        name: "館",
                        description: "村の象徴になる大きな館。生産 +18%",
                        cost: 2400,
                        bonus_percent: 18,
                    },
                ],
            },
        ],
    },
    KindPaths {
        kind: "workshop",
        paths: [
            Path {
                tier: 1,
                required_level: 3,
                branches: [
                    Branch {
                        id: "forge",
                        name: "鍛冶場",
                        description: "道具を鍛える。生産 +5%",
                        cost: 400,
                        bonus_percent: 5,
                    },
                    Branch {
                        id: "laboratory",
                        name: "研究室",
                        description: "試作と実験の場。生産 +9%",
                        cost: 800,
                        bonus_percent: 9,
                    },
                ],
            },
            Path {
                tier: 2,
                required_level: 6,
                branches: [
                    Branch {
                        id: "factory",
                        name: "工場",
                        description: "大量生産の拠点。生産 +12%",
                        cost: 1400,
                        bonus_percent: 12,
                    },
                    Branch {
                        id: "institute",
                        name: "研究所",
                        description: "村いちばんの頭脳。生産 +18%",
                        cost: 2400,
                        bonus_percent: 18,
                    },
                ],
            },
        ],
    },
    KindPaths {
        kind: "shop",
        paths: [
            Path {
                tier: 1,
                required_level: 3,
                branches: [
                    Branch {
                        id: "market",
                        name: "市場",
                        description: "人が集まる市。生産 +5%",
                        cost: 400,
                        bonus_percent: 5,
                    },
                    Branch {
                        id: "inn",
                        name: "宿屋",
                        description: "旅人をもてなす。生産 +9%",
                        cost: 800,
                        bonus_percent: 9,
                    },
                ],
            },
            Path {
                tier: 2,
                required_level: 6,
                branches: [
                    Branch {
                        id: "department",
                        name: "百貨店",
                        description: "村の目抜き通り。生産 +12%",
                        cost: 1400,
                        bonus_percent: 12,
                    },
                    Branch {
                        id: "theater",
                        name: "劇場",
                        description: "文化の中心。生産 +18%",
                        cost: 2400,
                        bonus_percent: 18,
                    },
                ],
            },
        ],
    },
    KindPaths {
        kind: "arcade",
        paths: [
            Path {
                tier: 1,
                required_level: 3,
                branches: [
                    Branch {
                        id: "stage",
                        name: "舞台",
                        description: "大道芸の広場。生産 +5%",
                        cost: 400,
                        bonus_percent: 5,
                    },
                    Branch {
                        id: "arena",
                        name: "闘技場",
                        description: "試合で沸く。生産 +9%",
                        cost: 800,
                        bonus_percent: 9,
                    },
                ],
            },
            Path {
                tier: 2,
                required_level: 6,
                branches: [
                    Branch {
                        id: "colosseum",
                        name: "大闘技場",
                        description: "村じゅうの観客が集う。生産 +12%",
                        cost: 1400,
                        bonus_percent: 12,
                    },
                    Branch {
                        id: "festival",
                        name: "祭殿",
                        description: "祝祭の中心。生産 +18%",
                        cost: 2400,
                        bonus_percent: 18,
                    },
                ],
            },
        ],
    },
];

pub fn paths(kind: &str) -> Option<&'static KindPaths> {
    KINDS.iter().find(|entry| entry.kind == kind)
}

/// Looks up one branch and the level its tier needs.
pub fn choice(kind: &str, tier: i64, branch: &str) -> Option<(&'static Path, &'static Branch)> {
    let entry = paths(kind)?;
    let path = entry.paths.iter().find(|path| path.tier == tier)?;
    let branch = path.branches.iter().find(|item| item.id == branch)?;
    Some((path, branch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_two_tiers_with_distinct_priced_branches() {
        for kind in KINDS {
            assert_eq!(kind.paths.len(), 2);
            for path in &kind.paths {
                assert_eq!(path.branches.len(), 2);
                let (cheap, expensive) = (&path.branches[0], &path.branches[1]);
                assert_ne!(cheap.id, expensive.id);
                assert_ne!(cheap.bonus_percent, expensive.bonus_percent);
                assert!(
                    expensive.cost > cheap.cost && expensive.bonus_percent > cheap.bonus_percent,
                    "{} tier {} should trade gold for production",
                    kind.kind,
                    path.tier
                );
            }
        }
        let ids: Vec<&str> = KINDS
            .iter()
            .flat_map(|kind| kind.paths.iter())
            .flat_map(|path| path.branches.iter())
            .map(|branch| branch.id)
            .collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "branch ids must be unique");
    }

    #[test]
    fn lookup_respects_kind_tier_and_branch() {
        let (path, branch) = choice("home", 1, "villa").expect("home villa");
        assert_eq!(path.required_level, 3);
        assert_eq!(branch.cost, 800);
        assert!(choice("home", 1, "forge").is_none());
        assert!(choice("home", 3, "villa").is_none());
        assert!(choice("unknown", 1, "villa").is_none());
    }
}
