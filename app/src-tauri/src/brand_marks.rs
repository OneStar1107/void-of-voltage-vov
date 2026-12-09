//! Self-drawn 16 x 16 dot-matrix brand marks for the tray icon.
//!
//! Every mark below is sixteen strings of exactly sixteen characters: '#' is a
//! solid dot and '.' is empty. Each shape was drawn by hand for this project as
//! a deliberately simplified, abstract hint at one manufacturer (an eye, a
//! trident, a letter form, a keycap and so on). They are not the vendors' logos
//! and are not copies of official artwork; use them only as tray decoration.
//! No third-party image, icon or font takes part: the whole table is text.
//!
//! Lookup is by brand abbreviation, so callers pass the same short code the
//! panel shows ("ROG", "RAZ", "LOG" ...). Matching is case-insensitive and
//! ignores surrounding spaces. Anything not listed falls back to a neutral
//! battery outline, which keeps unknown brands readable without inventing a
//! logo for them.

/// ASUS / ROG: angular eye with a slit pupil.
static ROG: [&str; 16] = [
    "................",
    "................",
    "......####......",
    ".....##..##.....",
    "....##....##....",
    "...##......##...",
    "..##...##...##..",
    ".##...####...##.",
    ".##...####...##.",
    "..##...##...##..",
    "...##......##...",
    "....##....##....",
    ".....##..##.....",
    "......####......",
    "................",
    "................",
];

/// Razer: three serpent heads rising from one base.
static RAZ: [&str; 16] = [
    "................",
    ".......##.......",
    "..##...##...##..",
    "..###..##..###..",
    "..###..##..###..",
    "...##..##..##...",
    "...##..##..##...",
    "...##..##..##...",
    "....##.##.##....",
    "....##.##.##....",
    "....##.##.##....",
    ".....######.....",
    "...##########...",
    "..############..",
    "................",
    "................",
];

/// Logitech: heavy letter G.
static LOG: [&str; 16] = [
    "................",
    "................",
    "....########....",
    "...##########...",
    "...##......##...",
    "...##......##...",
    "...##......##...",
    "...##..######...",
    "...##..######...",
    "...##......##...",
    "...##......##...",
    "...##......##...",
    "...##########...",
    "....########....",
    "................",
    "................",
];

/// SteelSeries: target ring around a square iris.
static SSC: [&str; 16] = [
    "................",
    ".....######.....",
    "....########....",
    "...###....###...",
    "..##........##..",
    ".###........###.",
    ".##...####...##.",
    ".##...####...##.",
    ".##...####...##.",
    ".##...####...##.",
    ".###........###.",
    "..##........##..",
    "...###....###...",
    "....########....",
    ".....######.....",
    "................",
];

/// HyperX: heavy letter X.
static HYP: [&str; 16] = [
    "................",
    ".##..........##.",
    ".###........###.",
    ".####......####.",
    "..####....####..",
    "...####..####...",
    "....########....",
    ".....######.....",
    ".....######.....",
    "....########....",
    "...####..####...",
    "..####....####..",
    ".####......####.",
    ".###........###.",
    ".##..........##.",
    "................",
];

/// Corsair: mast, two sails and a hull.
static COR: [&str; 16] = [
    "................",
    "................",
    ".......##.......",
    ".......###......",
    ".......####.....",
    ".......#####....",
    "..##...######...",
    "..###..######...",
    "..####.######...",
    "...#########....",
    "....########....",
    "...##########...",
    "..############..",
    "......####......",
    "................",
    "................",
];

/// Keychron: keycap outline with a stem.
static KCH: [&str; 16] = [
    "................",
    "...##########...",
    "..############..",
    "..##........##..",
    "..##........##..",
    "..##........##..",
    "..##........##..",
    "..##........##..",
    "..##........##..",
    "..##........##..",
    "..##........##..",
    "..############..",
    "...##########...",
    "......####......",
    "......####......",
    "................",
];

/// Glorious: four point sparkle.
static GLO: [&str; 16] = [
    "................",
    ".......##.......",
    ".......##.......",
    ".......##.......",
    "..#....##....#..",
    "..##..####..##..",
    "..############..",
    ".##############.",
    ".##############.",
    "..############..",
    "..##..####..##..",
    "..#....##....#..",
    ".......##.......",
    ".......##.......",
    ".......##.......",
    "................",
];

/// VGN: heavy letter V on a baseline.
static VGN: [&str; 16] = [
    "................",
    ".###........###.",
    ".###........###.",
    ".####......####.",
    "..###......###..",
    "..####....####..",
    "...###....###...",
    "...####..####...",
    "....###..###....",
    "....########....",
    ".....######.....",
    ".....######.....",
    "......####......",
    "......####......",
    "...##########...",
    "................",
];

/// Nintendo Switch: two Joy-Con bodies, cross pad left, round button right.
static NS: [&str; 16] = [
    "................",
    "................",
    ".######..######.",
    ".#....#..#....#.",
    ".#....#..#....#.",
    ".#.##.#..#....#.",
    ".#.##.#..#.##.#.",
    ".######..##..##.",
    ".######..##..##.",
    ".#.##.#..#.##.#.",
    ".#.##.#..#....#.",
    ".#....#..#....#.",
    ".#....#..#....#.",
    ".######..######.",
    "................",
    "................",
];

/// Xbox: ring with a bold X inside, deliberately not the sphere mark.
static XBX: [&str; 16] = [
    ".......##.......",
    "....########....",
    "...####..####...",
    "..###......###..",
    ".###........###.",
    ".##..#....#..##.",
    ".##...#..#...##.",
    "##.....##.....##",
    "##.....##.....##",
    ".##...#..#...##.",
    ".##..#....#..##.",
    ".###........###.",
    "..###......###..",
    "...####..####...",
    "....########....",
    ".......##.......",
];

/// MCHOSE: heavy letter M.
static MCH: [&str; 16] = [
    "................",
    ".##..........##.",
    ".###........###.",
    ".####......####.",
    ".##.##....##.##.",
    ".##..##..##..##.",
    ".##...####...##.",
    ".##....##....##.",
    ".##..........##.",
    ".##..........##.",
    ".##..........##.",
    ".##..........##.",
    ".##..........##.",
    ".##..........##.",
    "................",
    "................",
];

/// Sony: blocky letter S, not the PlayStation mark.
static SNY: [&str; 16] = [
    "................",
    "................",
    "....#########...",
    "....#########...",
    "....##..........",
    "....##..........",
    "....##..........",
    "....#########...",
    "....#########...",
    "...........##...",
    "...........##...",
    "...........##...",
    "...##########...",
    "...##########...",
    "................",
    "................",
];

/// Xiberia: heavy X under a headset arc, kept apart from the plain X.
static XIB: [&str; 16] = [
    "................",
    "...##########...",
    "..############..",
    ".###........###.",
    ".##..........##.",
    "................",
    ".##..........##.",
    ".###........###.",
    "..###......###..",
    "...###....###...",
    "....########....",
    "...####..####...",
    "..###......###..",
    ".###........###.",
    ".##..........##.",
    "................",
];

/// Unknown brand: plain battery outline, neutral and level free.
static GENERIC: [&str; 16] = [
    "................",
    "................",
    "................",
    "................",
    ".###########....",
    ".###########....",
    ".##.......##....",
    ".##.......##.##.",
    ".##.......##.##.",
    ".##.......##.##.",
    ".##.......##....",
    ".###########....",
    ".###########....",
    "................",
    "................",
    "................",
];

/// Compile-time guard: every row of every mark must be sixteen dots wide, so a
/// mistyped row fails the build instead of drawing a skewed mark at runtime.
const fn rows_are_16_wide(mark: &[&str; 16]) -> bool {
    let mut row = 0;
    while row < mark.len() {
        if mark[row].len() != 16 {
            return false;
        }
        row += 1;
    }
    true
}

const _: () = {
    assert!(rows_are_16_wide(&ROG));
    assert!(rows_are_16_wide(&RAZ));
    assert!(rows_are_16_wide(&LOG));
    assert!(rows_are_16_wide(&SSC));
    assert!(rows_are_16_wide(&HYP));
    assert!(rows_are_16_wide(&COR));
    assert!(rows_are_16_wide(&KCH));
    assert!(rows_are_16_wide(&GLO));
    assert!(rows_are_16_wide(&VGN));
    assert!(rows_are_16_wide(&NS));
    assert!(rows_are_16_wide(&XBX));
    assert!(rows_are_16_wide(&MCH));
    assert!(rows_are_16_wide(&SNY));
    assert!(rows_are_16_wide(&XIB));
    assert!(rows_are_16_wide(&GENERIC));
};

/// Return the mark for a brand abbreviation.
///
/// The two or three letter codes used by the app are accepted directly, and the
/// longer names are accepted as aliases so callers that only have a display
/// name still land on the right shape.
pub fn mark_for(brand_abbr: &str) -> &'static [&'static str; 16] {
    let key = brand_abbr.trim().to_ascii_uppercase();
    match key.as_str() {
        "ROG" | "ASUS" | "ASUSROG" | "ASUS ROG" | "REPUBLIC OF GAMERS" => &ROG,
        "RAZ" | "RZR" | "RAZER" => &RAZ,
        "LOG" | "LOGI" | "LOGITECH" => &LOG,
        "SSC" | "SS" | "STEELSERIES" | "STEEL SERIES" => &SSC,
        "HYP" | "HX" | "HYPERX" | "HYPER X" => &HYP,
        "COR" | "CORSAIR" => &COR,
        "KCH" | "KEY" | "KEYCHRON" => &KCH,
        "GLO" | "GLOR" | "GLORIOUS" => &GLO,
        "VGN" => &VGN,
        "NS" | "NIN" | "NINTENDO" | "SWITCH" => &NS,
        "XBX" | "XBOX" => &XBX,
        "MCH" | "MCHOSE" => &MCH,
        "SNY" | "SONY" | "PS" | "PLAYSTATION" => &SNY,
        "XIB" | "XIBERIA" => &XIB,
        _ => &GENERIC,
    }
}
