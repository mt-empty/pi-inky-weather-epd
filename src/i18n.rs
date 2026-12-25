use anyhow::{bail, Result};
use jiff::{
    civil::Weekday,
    fmt::strtime::{BrokenDownTime, Config, PosixCustom},
    ZonedDateTime,
};
use serde::Deserialize;
use strum_macros::{Display as StrumDisplay, EnumIter};

/// A supported UI language (`render_options.language`), deserialized
/// directly from config
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, EnumIter, Deserialize, StrumDisplay)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Fr,
    De,
    Es,
    Ja,
    Ru,
    Uk,
    It,
    Pt,
    Nl,
    Pl,
    Sv,
    #[serde(alias = "no")]
    Nb,
    Da,
    Cs,
}

impl Language {
    /// Whether this language's native clock convention is 12-hour or 24-hour.
    pub fn uses_twelve_hour_clock(self) -> bool {
        match self {
            Self::En => true,
            Self::Fr
            | Self::De
            | Self::Es
            | Self::Ja
            | Self::Ru
            | Self::Uk
            | Self::It
            | Self::Pt
            | Self::Nl
            | Self::Pl
            | Self::Sv
            | Self::Nb
            | Self::Da
            | Self::Cs => false,
        }
    }

    /// The header date format used when `render_options.date_format` is not
    /// set. Each follows the language's own word order and punctuation; for
    /// ru/uk/pl/cs, `%B` is the genitive month form, which is only correct
    /// directly after a day number.
    pub fn default_date_format(self) -> &'static str {
        match self {
            Self::En => "%A, %d %B",
            Self::Fr | Self::It | Self::Nl | Self::Sv => "%A %-d %B",
            Self::De => "%A, %-d. %B",
            Self::Es | Self::Pt => "%A, %-d de %B",
            Self::Ja => "%B%-d日 (%a)",
            Self::Ru | Self::Uk | Self::Pl => "%A, %-d %B",
            Self::Nb | Self::Da | Self::Cs => "%A %-d. %B",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter)]
pub enum TranslationKey {
    Feels,
    Like,
    Metric,
    Now,
    Max,
}

pub fn translate(key: TranslationKey, language: Language) -> &'static str {
    match (language, key) {
        (Language::En, TranslationKey::Feels) => "Feels",
        (Language::En, TranslationKey::Like) => "Like",
        (Language::En, TranslationKey::Metric) => "Metric",
        (Language::En, TranslationKey::Now) => "Now",
        (Language::En, TranslationKey::Max) => "Max",
        (Language::Fr, TranslationKey::Feels) => "Ress",
        (Language::Fr, TranslationKey::Like) => "comme",
        (Language::Fr, TranslationKey::Metric) => "Mesure",
        (Language::Fr, TranslationKey::Now) => "Maint",
        (Language::Fr, TranslationKey::Max) => "Max",
        (Language::De, TranslationKey::Feels) => "Gef",
        (Language::De, TranslationKey::Like) => "wie",
        (Language::De, TranslationKey::Metric) => "Wert",
        (Language::De, TranslationKey::Now) => "Jetzt",
        (Language::De, TranslationKey::Max) => "Max",
        (Language::Es, TranslationKey::Feels) => "Se",
        (Language::Es, TranslationKey::Like) => "siente",
        (Language::Es, TranslationKey::Metric) => "Medida",
        (Language::Es, TranslationKey::Now) => "Ahora",
        (Language::Es, TranslationKey::Max) => "Max",
        (Language::Ja, TranslationKey::Feels) => "体感",
        (Language::Ja, TranslationKey::Like) => "温度",
        (Language::Ja, TranslationKey::Metric) => "指標",
        (Language::Ja, TranslationKey::Now) => "今",
        (Language::Ja, TranslationKey::Max) => "最大",
        (Language::Ru, TranslationKey::Feels) => "Ощущ",
        (Language::Ru, TranslationKey::Like) => "как",
        (Language::Ru, TranslationKey::Metric) => "Знач",
        (Language::Ru, TranslationKey::Now) => "Сейч",
        (Language::Ru, TranslationKey::Max) => "Макс",
        (Language::Uk, TranslationKey::Feels) => "Відч",
        (Language::Uk, TranslationKey::Like) => "як",
        (Language::Uk, TranslationKey::Metric) => "Знач",
        (Language::Uk, TranslationKey::Now) => "Нині",
        (Language::Uk, TranslationKey::Max) => "Макс",
        (Language::It, TranslationKey::Feels) => "Perc",
        (Language::It, TranslationKey::Like) => "come",
        (Language::It, TranslationKey::Metric) => "Valore",
        (Language::It, TranslationKey::Now) => "Ora",
        (Language::It, TranslationKey::Max) => "Max",
        (Language::Pt, TranslationKey::Feels) => "Sens",
        (Language::Pt, TranslationKey::Like) => "como",
        (Language::Pt, TranslationKey::Metric) => "Valor",
        (Language::Pt, TranslationKey::Now) => "Agora",
        (Language::Pt, TranslationKey::Max) => "Máx",
        (Language::Nl, TranslationKey::Feels) => "Voelt",
        (Language::Nl, TranslationKey::Like) => "als",
        (Language::Nl, TranslationKey::Metric) => "Maat",
        (Language::Nl, TranslationKey::Now) => "Nu",
        (Language::Nl, TranslationKey::Max) => "Max",
        (Language::Pl, TranslationKey::Feels) => "Odcz",
        (Language::Pl, TranslationKey::Like) => "jak",
        (Language::Pl, TranslationKey::Metric) => "Wart",
        (Language::Pl, TranslationKey::Now) => "Teraz",
        (Language::Pl, TranslationKey::Max) => "Maks",
        (Language::Sv, TranslationKey::Feels) => "Känns",
        (Language::Sv, TranslationKey::Like) => "som",
        (Language::Sv, TranslationKey::Metric) => "Värde",
        (Language::Sv, TranslationKey::Now) => "Nu",
        (Language::Sv, TranslationKey::Max) => "Max",
        (Language::Nb, TranslationKey::Feels) => "Føles",
        (Language::Nb, TranslationKey::Like) => "som",
        (Language::Nb, TranslationKey::Metric) => "Verdi",
        (Language::Nb, TranslationKey::Now) => "Nå",
        (Language::Nb, TranslationKey::Max) => "Maks",
        (Language::Da, TranslationKey::Feels) => "Føles",
        (Language::Da, TranslationKey::Like) => "som",
        (Language::Da, TranslationKey::Metric) => "Værdi",
        (Language::Da, TranslationKey::Now) => "Nu",
        (Language::Da, TranslationKey::Max) => "Maks",
        (Language::Cs, TranslationKey::Feels) => "Pocit",
        (Language::Cs, TranslationKey::Like) => "jako",
        (Language::Cs, TranslationKey::Metric) => "Hodn",
        (Language::Cs, TranslationKey::Now) => "Nyní",
        (Language::Cs, TranslationKey::Max) => "Max",
    }
}

pub fn weekday_short(weekday: Weekday, language: Language) -> &'static str {
    match language {
        Language::En => match weekday {
            Weekday::Monday => "Mon",
            Weekday::Tuesday => "Tue",
            Weekday::Wednesday => "Wed",
            Weekday::Thursday => "Thu",
            Weekday::Friday => "Fri",
            Weekday::Saturday => "Sat",
            Weekday::Sunday => "Sun",
        },
        Language::Fr => match weekday {
            Weekday::Monday => "Lun",
            Weekday::Tuesday => "Mar",
            Weekday::Wednesday => "Mer",
            Weekday::Thursday => "Jeu",
            Weekday::Friday => "Ven",
            Weekday::Saturday => "Sam",
            Weekday::Sunday => "Dim",
        },
        Language::De => match weekday {
            Weekday::Monday => "Mo",
            Weekday::Tuesday => "Di",
            Weekday::Wednesday => "Mi",
            Weekday::Thursday => "Do",
            Weekday::Friday => "Fr",
            Weekday::Saturday => "Sa",
            Weekday::Sunday => "So",
        },
        Language::Es => match weekday {
            Weekday::Monday => "Lun",
            Weekday::Tuesday => "Mar",
            Weekday::Wednesday => "Mie",
            Weekday::Thursday => "Jue",
            Weekday::Friday => "Vie",
            Weekday::Saturday => "Sab",
            Weekday::Sunday => "Dom",
        },
        Language::Ja => match weekday {
            Weekday::Monday => "月",
            Weekday::Tuesday => "火",
            Weekday::Wednesday => "水",
            Weekday::Thursday => "木",
            Weekday::Friday => "金",
            Weekday::Saturday => "土",
            Weekday::Sunday => "日",
        },
        Language::Ru => match weekday {
            Weekday::Monday => "Пн",
            Weekday::Tuesday => "Вт",
            Weekday::Wednesday => "Ср",
            Weekday::Thursday => "Чт",
            Weekday::Friday => "Пт",
            Weekday::Saturday => "Сб",
            Weekday::Sunday => "Вс",
        },
        Language::Uk => match weekday {
            Weekday::Monday => "Пн",
            Weekday::Tuesday => "Вт",
            Weekday::Wednesday => "Ср",
            Weekday::Thursday => "Чт",
            Weekday::Friday => "Пт",
            Weekday::Saturday => "Сб",
            Weekday::Sunday => "Нд",
        },
        Language::It => match weekday {
            Weekday::Monday => "Lun",
            Weekday::Tuesday => "Mar",
            Weekday::Wednesday => "Mer",
            Weekday::Thursday => "Gio",
            Weekday::Friday => "Ven",
            Weekday::Saturday => "Sab",
            Weekday::Sunday => "Dom",
        },
        Language::Pt => match weekday {
            Weekday::Monday => "Seg",
            Weekday::Tuesday => "Ter",
            Weekday::Wednesday => "Qua",
            Weekday::Thursday => "Qui",
            Weekday::Friday => "Sex",
            Weekday::Saturday => "Sáb",
            Weekday::Sunday => "Dom",
        },
        Language::Nl => match weekday {
            Weekday::Monday => "Ma",
            Weekday::Tuesday => "Di",
            Weekday::Wednesday => "Wo",
            Weekday::Thursday => "Do",
            Weekday::Friday => "Vr",
            Weekday::Saturday => "Za",
            Weekday::Sunday => "Zo",
        },
        Language::Pl => match weekday {
            Weekday::Monday => "Pn",
            Weekday::Tuesday => "Wt",
            Weekday::Wednesday => "Śr",
            Weekday::Thursday => "Cz",
            Weekday::Friday => "Pt",
            Weekday::Saturday => "So",
            Weekday::Sunday => "Nd",
        },
        Language::Sv => match weekday {
            Weekday::Monday => "Mån",
            Weekday::Tuesday => "Tis",
            Weekday::Wednesday => "Ons",
            Weekday::Thursday => "Tor",
            Weekday::Friday => "Fre",
            Weekday::Saturday => "Lör",
            Weekday::Sunday => "Sön",
        },
        Language::Nb => match weekday {
            Weekday::Monday => "Man",
            Weekday::Tuesday => "Tir",
            Weekday::Wednesday => "Ons",
            Weekday::Thursday => "Tor",
            Weekday::Friday => "Fre",
            Weekday::Saturday => "Lør",
            Weekday::Sunday => "Søn",
        },
        Language::Da => match weekday {
            Weekday::Monday => "Man",
            Weekday::Tuesday => "Tir",
            Weekday::Wednesday => "Ons",
            Weekday::Thursday => "Tor",
            Weekday::Friday => "Fre",
            Weekday::Saturday => "Lør",
            Weekday::Sunday => "Søn",
        },
        Language::Cs => match weekday {
            Weekday::Monday => "Po",
            Weekday::Tuesday => "Út",
            Weekday::Wednesday => "St",
            Weekday::Thursday => "Čt",
            Weekday::Friday => "Pá",
            Weekday::Saturday => "So",
            Weekday::Sunday => "Ne",
        },
    }
}

pub fn weekday_long(weekday: Weekday, language: Language) -> &'static str {
    match language {
        Language::En => match weekday {
            Weekday::Monday => "Monday",
            Weekday::Tuesday => "Tuesday",
            Weekday::Wednesday => "Wednesday",
            Weekday::Thursday => "Thursday",
            Weekday::Friday => "Friday",
            Weekday::Saturday => "Saturday",
            Weekday::Sunday => "Sunday",
        },
        Language::Fr => match weekday {
            Weekday::Monday => "Lundi",
            Weekday::Tuesday => "Mardi",
            Weekday::Wednesday => "Mercredi",
            Weekday::Thursday => "Jeudi",
            Weekday::Friday => "Vendredi",
            Weekday::Saturday => "Samedi",
            Weekday::Sunday => "Dimanche",
        },
        Language::De => match weekday {
            Weekday::Monday => "Montag",
            Weekday::Tuesday => "Dienstag",
            Weekday::Wednesday => "Mittwoch",
            Weekday::Thursday => "Donnerstag",
            Weekday::Friday => "Freitag",
            Weekday::Saturday => "Samstag",
            Weekday::Sunday => "Sonntag",
        },
        Language::Es => match weekday {
            Weekday::Monday => "Lunes",
            Weekday::Tuesday => "Martes",
            Weekday::Wednesday => "Miércoles",
            Weekday::Thursday => "Jueves",
            Weekday::Friday => "Viernes",
            Weekday::Saturday => "Sábado",
            Weekday::Sunday => "Domingo",
        },
        Language::Ja => match weekday {
            Weekday::Monday => "月曜日",
            Weekday::Tuesday => "火曜日",
            Weekday::Wednesday => "水曜日",
            Weekday::Thursday => "木曜日",
            Weekday::Friday => "金曜日",
            Weekday::Saturday => "土曜日",
            Weekday::Sunday => "日曜日",
        },
        Language::Ru => match weekday {
            Weekday::Monday => "Понедельник",
            Weekday::Tuesday => "Вторник",
            Weekday::Wednesday => "Среда",
            Weekday::Thursday => "Четверг",
            Weekday::Friday => "Пятница",
            Weekday::Saturday => "Суббота",
            Weekday::Sunday => "Воскресенье",
        },
        Language::Uk => match weekday {
            Weekday::Monday => "Понеділок",
            Weekday::Tuesday => "Вівторок",
            Weekday::Wednesday => "Середа",
            Weekday::Thursday => "Четвер",
            Weekday::Friday => "П’ятниця",
            Weekday::Saturday => "Субота",
            Weekday::Sunday => "Неділя",
        },
        Language::It => match weekday {
            Weekday::Monday => "Lunedì",
            Weekday::Tuesday => "Martedì",
            Weekday::Wednesday => "Mercoledì",
            Weekday::Thursday => "Giovedì",
            Weekday::Friday => "Venerdì",
            Weekday::Saturday => "Sabato",
            Weekday::Sunday => "Domenica",
        },
        Language::Pt => match weekday {
            Weekday::Monday => "Segunda",
            Weekday::Tuesday => "Terça",
            Weekday::Wednesday => "Quarta",
            Weekday::Thursday => "Quinta",
            Weekday::Friday => "Sexta",
            Weekday::Saturday => "Sábado",
            Weekday::Sunday => "Domingo",
        },
        Language::Nl => match weekday {
            Weekday::Monday => "Maandag",
            Weekday::Tuesday => "Dinsdag",
            Weekday::Wednesday => "Woensdag",
            Weekday::Thursday => "Donderdag",
            Weekday::Friday => "Vrijdag",
            Weekday::Saturday => "Zaterdag",
            Weekday::Sunday => "Zondag",
        },
        Language::Pl => match weekday {
            Weekday::Monday => "Poniedziałek",
            Weekday::Tuesday => "Wtorek",
            Weekday::Wednesday => "Środa",
            Weekday::Thursday => "Czwartek",
            Weekday::Friday => "Piątek",
            Weekday::Saturday => "Sobota",
            Weekday::Sunday => "Niedziela",
        },
        Language::Sv => match weekday {
            Weekday::Monday => "Måndag",
            Weekday::Tuesday => "Tisdag",
            Weekday::Wednesday => "Onsdag",
            Weekday::Thursday => "Torsdag",
            Weekday::Friday => "Fredag",
            Weekday::Saturday => "Lördag",
            Weekday::Sunday => "Söndag",
        },
        Language::Nb => match weekday {
            Weekday::Monday => "Mandag",
            Weekday::Tuesday => "Tirsdag",
            Weekday::Wednesday => "Onsdag",
            Weekday::Thursday => "Torsdag",
            Weekday::Friday => "Fredag",
            Weekday::Saturday => "Lørdag",
            Weekday::Sunday => "Søndag",
        },
        Language::Da => match weekday {
            Weekday::Monday => "Mandag",
            Weekday::Tuesday => "Tirsdag",
            Weekday::Wednesday => "Onsdag",
            Weekday::Thursday => "Torsdag",
            Weekday::Friday => "Fredag",
            Weekday::Saturday => "Lørdag",
            Weekday::Sunday => "Søndag",
        },
        Language::Cs => match weekday {
            Weekday::Monday => "Pondělí",
            Weekday::Tuesday => "Úterý",
            Weekday::Wednesday => "Středa",
            Weekday::Thursday => "Čtvrtek",
            Weekday::Friday => "Pátek",
            Weekday::Saturday => "Sobota",
            Weekday::Sunday => "Neděle",
        },
    }
}

pub fn month_short(month: i8, language: Language) -> &'static str {
    match language {
        Language::En => match month {
            1 => "Jan",
            2 => "Feb",
            3 => "Mar",
            4 => "Apr",
            5 => "May",
            6 => "Jun",
            7 => "Jul",
            8 => "Aug",
            9 => "Sep",
            10 => "Oct",
            11 => "Nov",
            12 => "Dec",
            _ => "",
        },
        Language::Fr => match month {
            1 => "janv",
            2 => "févr",
            3 => "mars",
            4 => "avr",
            5 => "mai",
            6 => "juin",
            7 => "juil",
            8 => "août",
            9 => "sept",
            10 => "oct",
            11 => "nov",
            12 => "déc",
            _ => "",
        },
        Language::De => match month {
            1 => "Jan",
            2 => "Feb",
            3 => "Mar",
            4 => "Apr",
            5 => "Mai",
            6 => "Jun",
            7 => "Jul",
            8 => "Aug",
            9 => "Sep",
            10 => "Okt",
            11 => "Nov",
            12 => "Dez",
            _ => "",
        },
        Language::Es => match month {
            1 => "ene",
            2 => "feb",
            3 => "mar",
            4 => "abr",
            5 => "may",
            6 => "jun",
            7 => "jul",
            8 => "ago",
            9 => "sep",
            10 => "oct",
            11 => "nov",
            12 => "dic",
            _ => "",
        },
        Language::Ja => match month {
            1 => "1月",
            2 => "2月",
            3 => "3月",
            4 => "4月",
            5 => "5月",
            6 => "6月",
            7 => "7月",
            8 => "8月",
            9 => "9月",
            10 => "10月",
            11 => "11月",
            12 => "12月",
            _ => "",
        },
        Language::Ru => match month {
            1 => "янв",
            2 => "фев",
            3 => "мар",
            4 => "апр",
            5 => "мая",
            6 => "июн",
            7 => "июл",
            8 => "авг",
            9 => "сен",
            10 => "окт",
            11 => "ноя",
            12 => "дек",
            _ => "",
        },
        Language::Uk => match month {
            1 => "січ",
            2 => "лют",
            3 => "бер",
            4 => "кві",
            5 => "тра",
            6 => "чер",
            7 => "лип",
            8 => "сер",
            9 => "вер",
            10 => "жов",
            11 => "лис",
            12 => "гру",
            _ => "",
        },
        Language::It => match month {
            1 => "gen",
            2 => "feb",
            3 => "mar",
            4 => "apr",
            5 => "mag",
            6 => "giu",
            7 => "lug",
            8 => "ago",
            9 => "set",
            10 => "ott",
            11 => "nov",
            12 => "dic",
            _ => "",
        },
        Language::Pt => match month {
            1 => "jan",
            2 => "fev",
            3 => "mar",
            4 => "abr",
            5 => "mai",
            6 => "jun",
            7 => "jul",
            8 => "ago",
            9 => "set",
            10 => "out",
            11 => "nov",
            12 => "dez",
            _ => "",
        },
        Language::Nl => match month {
            1 => "jan",
            2 => "feb",
            3 => "mrt",
            4 => "apr",
            5 => "mei",
            6 => "jun",
            7 => "jul",
            8 => "aug",
            9 => "sep",
            10 => "okt",
            11 => "nov",
            12 => "dec",
            _ => "",
        },
        Language::Pl => match month {
            1 => "sty",
            2 => "lut",
            3 => "mar",
            4 => "kwi",
            5 => "maj",
            6 => "cze",
            7 => "lip",
            8 => "sie",
            9 => "wrz",
            10 => "paź",
            11 => "lis",
            12 => "gru",
            _ => "",
        },
        Language::Sv => match month {
            1 => "jan",
            2 => "feb",
            3 => "mar",
            4 => "apr",
            5 => "maj",
            6 => "jun",
            7 => "jul",
            8 => "aug",
            9 => "sep",
            10 => "okt",
            11 => "nov",
            12 => "dec",
            _ => "",
        },
        Language::Nb => match month {
            1 => "jan",
            2 => "feb",
            3 => "mar",
            4 => "apr",
            5 => "mai",
            6 => "jun",
            7 => "jul",
            8 => "aug",
            9 => "sep",
            10 => "okt",
            11 => "nov",
            12 => "des",
            _ => "",
        },
        Language::Da => match month {
            1 => "jan",
            2 => "feb",
            3 => "mar",
            4 => "apr",
            5 => "maj",
            6 => "jun",
            7 => "jul",
            8 => "aug",
            9 => "sep",
            10 => "okt",
            11 => "nov",
            12 => "dec",
            _ => "",
        },
        Language::Cs => match month {
            1 => "led",
            2 => "úno",
            3 => "bře",
            4 => "dub",
            5 => "kvě",
            6 => "čvn",
            7 => "čvc",
            8 => "srp",
            9 => "zář",
            10 => "říj",
            11 => "lis",
            12 => "pro",
            _ => "",
        },
    }
}

pub fn month_long(month: i8, language: Language) -> &'static str {
    match language {
        Language::En => match month {
            1 => "January",
            2 => "February",
            3 => "March",
            4 => "April",
            5 => "May",
            6 => "June",
            7 => "July",
            8 => "August",
            9 => "September",
            10 => "October",
            11 => "November",
            12 => "December",
            _ => "",
        },
        Language::Fr => match month {
            1 => "janvier",
            2 => "février",
            3 => "mars",
            4 => "avril",
            5 => "mai",
            6 => "juin",
            7 => "juillet",
            8 => "août",
            9 => "septembre",
            10 => "octobre",
            11 => "novembre",
            12 => "décembre",
            _ => "",
        },
        Language::De => match month {
            1 => "Januar",
            2 => "Februar",
            3 => "März",
            4 => "April",
            5 => "Mai",
            6 => "Juni",
            7 => "Juli",
            8 => "August",
            9 => "September",
            10 => "Oktober",
            11 => "November",
            12 => "Dezember",
            _ => "",
        },
        Language::Es => match month {
            1 => "enero",
            2 => "febrero",
            3 => "marzo",
            4 => "abril",
            5 => "mayo",
            6 => "junio",
            7 => "julio",
            8 => "agosto",
            9 => "septiembre",
            10 => "octubre",
            11 => "noviembre",
            12 => "diciembre",
            _ => "",
        },
        Language::Ja => match month {
            1 => "1月",
            2 => "2月",
            3 => "3月",
            4 => "4月",
            5 => "5月",
            6 => "6月",
            7 => "7月",
            8 => "8月",
            9 => "9月",
            10 => "10月",
            11 => "11月",
            12 => "12月",
            _ => "",
        },
        Language::Ru => match month {
            1 => "января",
            2 => "февраля",
            3 => "марта",
            4 => "апреля",
            5 => "мая",
            6 => "июня",
            7 => "июля",
            8 => "августа",
            9 => "сентября",
            10 => "октября",
            11 => "ноября",
            12 => "декабря",
            _ => "",
        },
        Language::Uk => match month {
            1 => "січня",
            2 => "лютого",
            3 => "березня",
            4 => "квітня",
            5 => "травня",
            6 => "червня",
            7 => "липня",
            8 => "серпня",
            9 => "вересня",
            10 => "жовтня",
            11 => "листопада",
            12 => "грудня",
            _ => "",
        },
        Language::It => match month {
            1 => "gennaio",
            2 => "febbraio",
            3 => "marzo",
            4 => "aprile",
            5 => "maggio",
            6 => "giugno",
            7 => "luglio",
            8 => "agosto",
            9 => "settembre",
            10 => "ottobre",
            11 => "novembre",
            12 => "dicembre",
            _ => "",
        },
        Language::Pt => match month {
            1 => "janeiro",
            2 => "fevereiro",
            3 => "março",
            4 => "abril",
            5 => "maio",
            6 => "junho",
            7 => "julho",
            8 => "agosto",
            9 => "setembro",
            10 => "outubro",
            11 => "novembro",
            12 => "dezembro",
            _ => "",
        },
        Language::Nl => match month {
            1 => "januari",
            2 => "februari",
            3 => "maart",
            4 => "april",
            5 => "mei",
            6 => "juni",
            7 => "juli",
            8 => "augustus",
            9 => "september",
            10 => "oktober",
            11 => "november",
            12 => "december",
            _ => "",
        },
        Language::Pl => match month {
            1 => "stycznia",
            2 => "lutego",
            3 => "marca",
            4 => "kwietnia",
            5 => "maja",
            6 => "czerwca",
            7 => "lipca",
            8 => "sierpnia",
            9 => "września",
            10 => "października",
            11 => "listopada",
            12 => "grudnia",
            _ => "",
        },
        Language::Sv => match month {
            1 => "januari",
            2 => "februari",
            3 => "mars",
            4 => "april",
            5 => "maj",
            6 => "juni",
            7 => "juli",
            8 => "augusti",
            9 => "september",
            10 => "oktober",
            11 => "november",
            12 => "december",
            _ => "",
        },
        Language::Nb => match month {
            1 => "januar",
            2 => "februar",
            3 => "mars",
            4 => "april",
            5 => "mai",
            6 => "juni",
            7 => "juli",
            8 => "august",
            9 => "september",
            10 => "oktober",
            11 => "november",
            12 => "desember",
            _ => "",
        },
        Language::Da => match month {
            1 => "januar",
            2 => "februar",
            3 => "marts",
            4 => "april",
            5 => "maj",
            6 => "juni",
            7 => "juli",
            8 => "august",
            9 => "september",
            10 => "oktober",
            11 => "november",
            12 => "december",
            _ => "",
        },
        Language::Cs => match month {
            1 => "ledna",
            2 => "února",
            3 => "března",
            4 => "dubna",
            5 => "května",
            6 => "června",
            7 => "července",
            8 => "srpna",
            9 => "září",
            10 => "října",
            11 => "listopadu",
            12 => "prosince",
            _ => "",
        },
    }
}

/// Rewrites a user's `date_format` for jiff: weekday and month names become
/// null-byte-delimited sentinels when `localize` is set, and specifiers that
/// existing configs may use but jiff lacks or renders differently are expanded.
///
/// Walks one `%` token at a time so an escaped `%%A` is not misread as `%A`.
fn prepare_date_format(format: &str, localize: bool) -> Result<String> {
    let mut result = String::with_capacity(format.len());
    let mut chars = format.chars().peekable();

    while let Some(c) = chars.next() {
        if c != '%' {
            result.push(c);
            continue;
        }

        let mut flags = String::new();
        while let Some(flag) = chars.next_if(|c| "-_0^#".contains(*c) || c.is_ascii_digit()) {
            flags.push(flag);
        }
        let specifier = chars.next();

        match (flags.as_str(), specifier) {
            ("", Some('A')) if localize => result.push_str("\x00WL\x00"),
            ("", Some('a')) if localize => result.push_str("\x00WS\x00"),
            ("", Some('B')) if localize => result.push_str("\x00ML\x00"),
            ("", Some('b')) if localize => result.push_str("\x00MS\x00"),
            ("", Some('f')) => result.push_str("%9f"),
            ("", Some('v')) => result.push_str("%e-%b-%Y"),
            ("", Some('+')) => result.push_str("%Y-%m-%dT%H:%M:%S%.f%:z"),
            // jiff accepts these, but they would print untranslated English.
            (flags, Some(name @ ('A' | 'a' | 'B' | 'b' | 'h'))) if !flags.is_empty() => {
                bail!("flags are not supported on names: %{flags}{name}")
            }
            (flags, specifier) => {
                result.push('%');
                result.push_str(flags);
                result.extend(specifier);
            }
        }
    }

    Ok(result)
}

/// Renders `date` with a user-supplied strftime `format`, translating weekday
/// and month names. Errors if the format is invalid.
pub fn format_localized_date(
    date: &ZonedDateTime,
    format: &str,
    language: Language,
) -> Result<String> {
    let format = prepare_date_format(format, language != Language::En)?;
    let config = Config::new().custom(PosixCustom::new());
    let mut rendered = String::new();
    BrokenDownTime::from(date).format_with_config(&config, &format, &mut rendered)?;

    Ok(rendered
        .replace("\x00WL\x00", weekday_long(date.weekday(), language))
        .replace("\x00WS\x00", weekday_short(date.weekday(), language))
        .replace("\x00ML\x00", month_long(date.month(), language))
        .replace("\x00MS\x00", month_short(date.month(), language)))
}

#[cfg(test)]
mod tests {
    use super::{format_localized_date, weekday_short, Language};
    use crate::clock::{Clock, FixedClock};
    use crate::configs::validation::is_valid_date_format;
    use jiff::{
        civil::{self, Weekday},
        tz::TimeZone,
        ZonedDateTime,
    };
    use strum::IntoEnumIterator;

    fn test_date() -> ZonedDateTime {
        civil::date(2025, 10, 25)
            .at(12, 0, 0, 0)
            .to_zoned_datetime(TimeZone::UTC)
            .unwrap()
    }

    #[test]
    fn every_language_round_trips_through_its_config_code() {
        for language in Language::iter() {
            let code = language.to_string();
            assert_eq!(code.len(), 2, "{language:?} code {code:?} is not ISO 639-1");
            assert_eq!(
                serde_json::from_str::<Language>(&format!("{code:?}")).unwrap(),
                language
            );
        }
    }

    #[test]
    fn default_date_formats_render_grammatically() {
        let date = test_date();
        for (language, expected) in [
            (Language::En, "Saturday, 25 October"),
            (Language::De, "Samstag, 25. Oktober"),
            (Language::Es, "Sábado, 25 de octubre"),
            (Language::Ja, "10月25日 (土)"),
            (Language::Pt, "Sábado, 25 de outubro"),
            (Language::Pl, "Sobota, 25 października"),
            (Language::Cs, "Sobota 25. října"),
        ] {
            assert_eq!(
                format_localized_date(&date, language.default_date_format(), language).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn norwegian_accepts_both_nb_and_no() {
        assert_eq!(
            serde_json::from_str::<Language>("\"no\"").unwrap(),
            Language::Nb
        );
    }

    #[test]
    fn rejects_unsupported_language_code() {
        assert!(serde_json::from_str::<Language>("\"unknown\"").is_err());
    }

    #[test]
    fn returns_localized_weekday_abbreviations() {
        assert_eq!(weekday_short(Weekday::Monday, Language::Fr), "Lun");
        assert_eq!(weekday_short(Weekday::Tuesday, Language::De), "Di");
        assert_eq!(weekday_short(Weekday::Sunday, Language::Ja), "日");
        assert_eq!(weekday_short(Weekday::Saturday, Language::Ru), "Сб");
    }

    #[test]
    fn localizes_weekday_and_month_names_in_date_formats() {
        let date = test_date();

        assert_eq!(
            format_localized_date(&date, "%A, %d %B", Language::Fr).unwrap(),
            "Samedi, 25 octobre"
        );
        assert_eq!(
            format_localized_date(&date, "%a, %-d %b", Language::De).unwrap(),
            "Sa, 25 Okt"
        );
        // Russian months take the genitive case after a day number.
        assert_eq!(
            format_localized_date(&date, "%A, %d %B", Language::Ru).unwrap(),
            "Суббота, 25 октября"
        );
    }

    #[test]
    fn escaped_percent_before_a_specifier_letter_is_not_corrupted() {
        // "%%A" is strftime's escape for a literal "%A", not the weekday
        // specifier — a naive substring replace of "%A" would match inside
        // it.
        let date = test_date();
        assert_eq!(
            format_localized_date(&date, "%%A, %d %B", Language::Fr).unwrap(),
            "%A, 25 octobre"
        );
    }

    /// Users keep their `date_format` across upgrades, so every specifier here
    /// must stay valid and render the same.
    #[test]
    fn date_format_specifiers_are_stable() {
        let date = FixedClock::from_rfc3339("2025-12-05T22:05:07Z")
            .unwrap()
            .now_local(&TimeZone::get("Australia/Melbourne").unwrap());
        for (format, expected) in [
            ("%a", "Sat"),
            ("%b", "Dec"),
            ("%c", "Sat Dec  6 09:05:07 2025"),
            ("%d", "06"),
            ("%e", " 6"),
            ("%f", "000000000"),
            ("%g", "25"),
            ("%h", "Dec"),
            ("%j", "340"),
            ("%k", " 9"),
            ("%l", " 9"),
            ("%m", "12"),
            ("%n", "\n"),
            ("%p", "AM"),
            ("%q", "4"),
            ("%r", "09:05:07 AM"),
            ("%s", "1764972307"),
            ("%t", "\t"),
            ("%u", "6"),
            ("%v", " 6-Dec-2025"),
            ("%w", "6"),
            ("%x", "12/06/25"),
            ("%y", "25"),
            ("%z", "+1100"),
            ("%A", "Saturday"),
            ("%B", "December"),
            ("%C", "20"),
            ("%D", "12/06/25"),
            ("%F", "2025-12-06"),
            ("%G", "2025"),
            ("%H", "09"),
            ("%I", "09"),
            ("%M", "05"),
            ("%P", "am"),
            ("%R", "09:05"),
            ("%S", "07"),
            ("%T", "09:05:07"),
            ("%U", "48"),
            ("%V", "49"),
            ("%W", "48"),
            ("%X", "09:05:07"),
            ("%Y", "2025"),
            ("%Z", "AEDT"),
            ("%+", "2025-12-06T09:05:07+11:00"),
            ("%%", "%"),
            ("%:z", "+11:00"),
            ("%::z", "+11:00:00"),
            ("%:::z", "+11"),
            ("%.f", ""),
            ("%.3f", ".000"),
            ("%3f", "000"),
            ("%-d", "6"),
            ("%_d", " 6"),
            ("%0e", "06"),
            ("%-m", "12"),
            ("%_m", "12"),
            ("%-H", "9"),
            ("%-I", "9"),
            ("%_H", " 9"),
            ("%-j", "340"),
            ("%-y", "25"),
        ] {
            // Bracketed because validation trims, and some specifiers render
            // leading or trailing whitespace.
            let format = format!("[{format}]");
            assert!(is_valid_date_format(&format).is_ok(), "{format:?} rejected");
            assert_eq!(
                format_localized_date(&date, &format, Language::En).unwrap(),
                format!("[{expected}]"),
                "{format:?}"
            );
        }
    }

    /// Flags on name specifiers would bypass translation and print English.
    #[test]
    fn flagged_name_specifiers_are_rejected() {
        for format in ["%^A", "%#a", "%-B", "%_b", "%3A", "%^h"] {
            assert!(is_valid_date_format(format).is_err(), "{format:?} accepted");
        }
    }
}
