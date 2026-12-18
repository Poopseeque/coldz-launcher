//! 0.9.9 (18.12.2026): the sign-in through the COLDZ server turns on by itself.
//!
//! Alexander 18.12: «всё, что сейчас кнопки и галочки, должно происходить само». Players wrote «как войти, ничего не
//! понимаю»: the box «Всегда входить через сервер COLDZ» (0.9.2, README 7э) was unknown to them, and the card of FiveM's
//! failed sign-in (0.9.5, README 7ю) asked a question a new player cannot answer.
//!
//! Now, until the player has clicked the box himself, «Играть» turns the sign-in through the COLDZ server on when
//! * this PC is in Russia: the Windows region of the user is `RU` or the Windows time zone is a Russian one
//!   ([`in_russia`]); players from Ukraine and the rest of the world do not need it and would only see a Windows prompt;
//! * or it has been needed on this PC once (`settings.json signinNeeded`): the check said `via`, FiveM wrote «Failed to
//!   connect to authentication services» or showed «Error updating FiveM» (lib.rs `mark_signin_needed`).
//!
//! The player's own click wins over both, either way ([`decide`]). settings.json of 0.9.2–0.9.8: `signinAlways: true`
//! was a choice (the default was false), `false` was only the default ([`chosen`]).
//!
//! The pure part (what the region and the zone mean, what «Играть» does) is tested here; [`this_pc`] only asks Windows.

/// Windows time zones of Russia: the key names of `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones`
/// (checked on Windows 11 18.12.2026: all 21 are there, no other key names a Russian city).
pub const RU_ZONES: [&str; 21] = [
    "Kaliningrad Standard Time",
    "Russian Standard Time",
    "Russia Time Zone 3",
    "Astrakhan Standard Time",
    "Saratov Standard Time",
    "Volgograd Standard Time",
    "Ekaterinburg Standard Time",
    "Omsk Standard Time",
    "N. Central Asia Standard Time",
    "Altai Standard Time",
    "Tomsk Standard Time",
    "North Asia Standard Time",
    "North Asia East Standard Time",
    "Transbaikal Standard Time",
    "Yakutsk Standard Time",
    "Vladivostok Standard Time",
    "Sakhalin Standard Time",
    "Magadan Standard Time",
    "Russia Time Zone 10",
    "Russia Time Zone 11",
    "Kamchatka Standard Time",
];

/// The Windows region of the user (`GetUserDefaultGeoName`: ISO 3166 letters, or the UN M.49 number for regions
/// without letters) is Russia.
pub fn russian_geo(geo: &str) -> bool {
    let g = geo.trim();
    g.eq_ignore_ascii_case("RU") || g == "643"
}

/// The Windows time zone key (`TimeZoneKeyName`) is one of Russia's.
pub fn russian_zone(zone: &str) -> bool {
    let z = zone.trim();
    !z.is_empty() && RU_ZONES.iter().any(|r| r.eq_ignore_ascii_case(z))
}

/// This PC is in Russia: its region or its time zone says so (either: a player may keep an English Windows with the
/// region left at «United States», the clock is set to Moscow anyway; or the other way round).
pub fn in_russia(geo: &str, zone: &str) -> bool {
    russian_geo(geo) || russian_zone(zone)
}

/// Why «Играть» turns the sign-in through the COLDZ server on, or does not (the window shows it: app.js `prefs.signinReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The player clicked the box: on or off as he chose, the rules below do not count.
    Chosen,
    /// It was needed on this PC once (`signinNeeded`).
    Needed,
    /// This PC is in Russia.
    Region,
    /// Nothing says it is needed: off.
    Off,
}

impl Reason {
    pub fn key(self) -> &'static str {
        match self {
            Reason::Chosen => "chosen",
            Reason::Needed => "needed",
            Reason::Region => "region",
            Reason::Off => "off",
        }
    }
}

/// The player has chosen himself: the box was clicked in 0.9.9 (`signinChosen`), or it was ticked in 0.9.2–0.9.8
/// (`signinAlways: true`; false was the default then, nobody chose it).
pub fn chosen(signin_chosen: bool, signin_always: bool) -> bool {
    signin_chosen || signin_always
}

/// What «Играть» does with the sign-in through the COLDZ server: (turn it on, why). `always` — the box as saved.
pub fn decide(signin_chosen: bool, always: bool, needed: bool, russia: bool) -> (bool, Reason) {
    if chosen(signin_chosen, always) {
        (always, Reason::Chosen)
    } else if needed {
        (true, Reason::Needed)
    } else if russia {
        (true, Reason::Region)
    } else {
        (false, Reason::Off)
    }
}

/// The player said «no» himself (unticked the box): FiveM's failed sign-in brings the card with the button, as in 0.9.5.
pub fn refused(signin_chosen: bool, always: bool) -> bool {
    chosen(signin_chosen, always) && !always
}

/// (region, time zone key) of this PC as Windows says; empty when it does not.
#[cfg(windows)]
pub fn this_pc() -> (String, String) {
    use windows_sys::Win32::Globalization::GetUserDefaultGeoName;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;
    let mut buf = [0u16; 16];
    // Windows 10 1709+; before that the same value is in the registry
    let n = unsafe { GetUserDefaultGeoName(buf.as_mut_ptr(), buf.len() as i32) };
    let mut geo = if n > 1 { String::from_utf16_lossy(&buf[..(n as usize - 1)]) } else { String::new() };
    if geo.is_empty() {
        geo = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Control Panel\International\Geo")
            .and_then(|k| k.get_value::<String, _>("Name"))
            .unwrap_or_default();
    }
    let zone = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\TimeZoneInformation")
        .and_then(|k| k.get_value::<String, _>("TimeZoneKeyName"))
        .unwrap_or_default();
    (geo.trim().to_string(), zone.trim_end_matches('\0').trim().to_string())
}

#[cfg(not(windows))]
pub fn this_pc() -> (String, String) {
    (String::new(), String::new())
}

/// [`this_pc`] once per run (the region and the zone change only in Windows settings).
pub fn here() -> &'static (String, String) {
    static HERE: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
    HERE.get_or_init(this_pc)
}

/// This PC is in Russia ([`in_russia`] on [`here`]).
pub fn russia_here() -> bool {
    let (geo, zone) = here();
    in_russia(geo, zone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russia_by_region_or_zone() {
        // the region: letters, the M.49 number, any case
        for geo in ["RU", "ru", " RU ", "643"] {
            assert!(russian_geo(geo), "{geo}");
            assert!(in_russia(geo, "Eastern Standard Time"), "{geo}");
        }
        // Ukraine, Belarus, Kazakhstan, the rest of the world: no
        for geo in ["UA", "804", "BY", "KZ", "US", "BR", "ES", "", "R", "RUS"] {
            assert!(!russian_geo(geo), "{geo}");
        }
        // every Russian zone, also with the region of another country (English Windows, clock set to Moscow)
        for z in RU_ZONES {
            assert!(russian_zone(z), "{z}");
            assert!(in_russia("US", z), "{z}");
        }
        assert!(russian_zone("russian standard time"));
        // the neighbours: Kyiv, Minsk, Astana, Tbilisi, Baku, Yerevan, Tashkent, Bishkek; and the world
        for z in [
            "FLE Standard Time", "Belarus Standard Time", "Central Asia Standard Time", "West Asia Standard Time",
            "Georgian Standard Time", "Azerbaijan Standard Time", "Caucasus Standard Time", "Eastern Standard Time",
            "E. South America Standard Time", "Romance Standard Time", "UTC", "", "Russian",
        ] {
            assert!(!russian_zone(z), "{z}");
            assert!(!in_russia("UA", z), "{z}");
        }
        // Ukraine with a Kyiv clock: no (an empty region, Windows did not say: the zone decides)
        assert!(!in_russia("UA", "FLE Standard Time"));
        assert!(!in_russia("", ""));
        assert!(in_russia("", "Russian Standard Time"));
    }

    /// Every combination: the player's choice wins, then «needed», then the region.
    #[test]
    fn what_play_does_with_the_sign_in() {
        use Reason::*;
        for needed in [false, true] {
            for russia in [false, true] {
                // chosen in 0.9.9: as he chose
                assert_eq!(decide(true, true, needed, russia), (true, Chosen));
                assert_eq!(decide(true, false, needed, russia), (false, Chosen));
                // ticked in 0.9.2–0.9.8 (signinChosen did not exist): his choice
                assert_eq!(decide(false, true, needed, russia), (true, Chosen));
            }
        }
        // not chosen: the rules
        assert_eq!(decide(false, false, true, false), (true, Needed));
        assert_eq!(decide(false, false, true, true), (true, Needed));
        assert_eq!(decide(false, false, false, true), (true, Region));
        assert_eq!(decide(false, false, false, false), (false, Off));
        assert_eq!([Chosen, Needed, Region, Off].map(Reason::key), ["chosen", "needed", "region", "off"]);
        // only an unticked box of his own is «no»
        assert!(refused(true, false));
        assert!(!refused(true, true) && !refused(false, true) && !refused(false, false));
    }

    #[test]
    fn this_pc_answers() {
        let (geo, zone) = this_pc();
        // prints what Windows says here; the result itself is the PC's
        println!("region {geo:?}, zone {zone:?}, Russia: {}", in_russia(&geo, &zone));
        assert!(geo.len() <= 3 && !geo.contains('\0'), "{geo:?}");
        #[cfg(windows)]
        assert!(!zone.is_empty() && !zone.contains('\0'), "{zone:?}");
    }
}
