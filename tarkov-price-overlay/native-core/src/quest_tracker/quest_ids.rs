// Old manual selections and OCR imports used guide IDs before the game data was available.
pub const HONEST_REVIEW_ID: &str = "6a764077161e4b45b101566e";
pub const LEGACY_HONEST_REVIEW_ID: &str = "honest-review";
pub const TEMP_HONEST_REVIEW_ID: &str = "ffffffff0000000000000416";

pub const QUEST_ALIASES: &[(&str, &str)] = &[
    (LEGACY_HONEST_REVIEW_ID, HONEST_REVIEW_ID),
    (TEMP_HONEST_REVIEW_ID, HONEST_REVIEW_ID),
    ("ffffffff0000000000000414", "6a880acc9216d0f5aa078305"),
    ("ffffffff000000000000041d", "6a880f5d9438980c42076efe"),
    ("ffffffff0000000000000422", "6a88270efbd24b6243010e6d"),
    ("ffffffff0000000000000423", "6a8814d20d25ca7b2908e13e"),
    ("ffffffff0000000000000424", "6a884d69d35a46046d0e808a"),
    ("ffffffff0000000000000425", "6a8819620d25ca7b2908e14d"),
    ("ffffffff0000000000000426", "6a881bcf20dba6e9d70597a3"),
    ("ffffffff0000000000000427", "6a8820cb1f2b560baf0408a1"),
    ("ffffffff0000000000000428", "6a8852bc184783d23e047902"),
    ("ffffffff0000000000000429", "6a88255e8636c03a2d09ba37"),
    ("ffffffff000000000000042a", "625d700cc48e6c62a440fab5"),
    ("ffffffff0000000000000415", "6a8b8266f47489e5720a63b7"),
    ("ffffffff0000000000000433", "6a76466e752258ce02073d07"),
    ("ffffffff0000000000000501", "6b13eec0a832ab56bd9466c3"),
    ("ffffffff0000000000000502", "6b13f16371f5d06a080fb627"),
];

pub fn canonical_quest_id(id: &str) -> &str {
    QUEST_ALIASES.iter().find_map(|&(old, current)| (id == old).then_some(current)).unwrap_or(id)
}
