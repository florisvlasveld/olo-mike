//! Amounts of money in words, for a voice that a service makes: such a voice
//! makes its sound as a model makes a sentence, and a figure is where it says
//! something else now and then (“1244” for 1.249; docs/MEASURED.md). The
//! voices of this computer read figures by rule.

/// `text` with its amounts of euros and dollars in words, as `lang` (“nl”)
/// says them, up to a million. What isn't plainly an amount stays.
pub fn spoken(text: &str, lang: &str) -> String {
    let Some(way) = WAYS.iter().find(|w| w.lang == lang) else { return text.to_owned() };
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(digit) = text[at..].find(|c: char| c.is_ascii_digit()).map(|i| at + i) {
        let Some(number) = Number::read(&text[digit..], way) else {
            // Past all of what this figure belongs to (“14:30”, “3.0.1”).
            let end = text[digit..].find(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | ',' | ':' | '/' | '-'))).map_or(text.len(), |i| digit + i);
            out.push_str(&text[at..end]);
            at = end;
            continue;
        };
        let (before, end) = (&text[at..digit], digit + number.len);
        // The sign before it, or the sign or the word after it.
        let sign = before.trim_end_matches([' ', '\u{a0}', '\u{202f}']);
        let (money, before, end) = if let Some(m) = way.money.iter().find(|m| sign.ends_with(m.sign)) {
            (Some(m), &sign[..sign.len() - m.sign.len()], end)
        } else {
            let after = text[end..].trim_start_matches([' ', '\u{a0}', '\u{202f}']);
            let word = &after[..after.find(|c: char| !c.is_alphabetic()).unwrap_or(after.len())];
            let found = way.money.iter().find_map(|m| if after.starts_with(m.sign) { Some((m, m.sign.len())) } else { [m.one, m.many].contains(&word).then_some((m, word.len())) });
            match found {
                Some((m, len)) => (Some(m), before, text.len() - after.len() + len),
                None => (None, before, end),
            }
        };
        out.push_str(before);
        match money {
            Some(m) => out.push_str(&way.amount(&number, m)),
            None => out.push_str(&text[digit..end]),
        }
        at = end;
    }
    out + &text[at..]
}

struct Number {
    whole: u32,
    cents: u32,
    len: usize,
}

impl Number {
    /// The number `text` begins with, as `way` writes it: thousands apart or
    /// not, and two decimals or none. None for anything else that begins
    /// with a digit (a time, a version, “1,249” in Dutch).
    fn read(text: &str, way: &Way) -> Option<Number> {
        let digits = |t: &str| t.bytes().take_while(u8::is_ascii_digit).count();
        let mut len = digits(text);
        let mut whole = text[..len].to_owned();
        while whole.len() < 7
            && let Some(sep) = text[len..].chars().next().filter(|c| way.thousands.contains(c))
            && digits(&text[len + sep.len_utf8()..]) == 3
            && (len <= 3 || whole.len() > len.min(3))
        {
            let from = len + sep.len_utf8();
            whole.push_str(&text[from..from + 3]);
            len = from + 3;
        }
        let mut cents = 0;
        if text[len..].starts_with(way.decimal) && digits(&text[len + 1..]) > 0 {
            let two = &text[len + 1..][..digits(&text[len + 1..])];
            cents = (two.len() == 2).then(|| two.parse().ok()).flatten()?;
            len += 3;
        }
        let mut after = text[len..].chars();
        let goes_on = match (after.next(), after.next()) {
            (Some('.' | ',' | ':' | '/' | '-'), Some(next)) => next.is_alphanumeric(),
            (Some(next), _) => next.is_alphanumeric() || next == '%',
            _ => false,
        };
        let whole: u32 = whole.parse().ok().filter(|n| *n < 1_000_000)?;
        (!goes_on).then_some(Number { whole, cents, len })
    }
}

struct Money {
    sign: &'static str,
    one: &'static str,
    many: &'static str,
    cent: &'static str,
    cents: &'static str,
}

/// How a language writes and says an amount.
struct Way {
    lang: &'static str,
    thousands: &'static [char],
    decimal: char,
    /// Between the whole and the cents.
    and: &'static str,
    money: [Money; 2],
    /// A number under a million, before a (male) noun.
    words: fn(u32) -> String,
}

impl Way {
    fn amount(&self, n: &Number, m: &Money) -> String {
        let part = |n: u32, one: &str, many: &str| format!("{} {}", (self.words)(n), if n == 1 { one } else { many });
        match (n.whole, n.cents) {
            (whole, 0) => part(whole, m.one, m.many),
            (0, cents) => part(cents, m.cent, m.cents),
            (whole, cents) => format!("{} {} {}", part(whole, m.one, m.many), self.and, part(cents, m.cent, m.cents)),
        }
    }
}

const fn money(euro: [&'static str; 2], dollar: [&'static str; 2], cent: [&'static str; 2]) -> [Money; 2] {
    [Money { sign: "€", one: euro[0], many: euro[1], cent: cent[0], cents: cent[1] }, Money { sign: "$", one: dollar[0], many: dollar[1], cent: cent[0], cents: cent[1] }]
}

const WAYS: [Way; 7] = [
    Way { lang: "en", thousands: &[','], decimal: '.', and: "and", money: money(["euro", "euros"], ["dollar", "dollars"], ["cent", "cents"]), words: english },
    Way { lang: "nl", thousands: &['.'], decimal: ',', and: "en", money: money(["euro", "euro"], ["dollar", "dollar"], ["cent", "cent"]), words: dutch },
    Way { lang: "de", thousands: &['.'], decimal: ',', and: "und", money: money(["Euro", "Euro"], ["Dollar", "Dollar"], ["Cent", "Cent"]), words: german },
    Way { lang: "fr", thousands: &[' ', '\u{a0}', '\u{202f}'], decimal: ',', and: "et", money: money(["euro", "euros"], ["dollar", "dollars"], ["centime", "centimes"]), words: french },
    Way { lang: "es", thousands: &['.', ' ', '\u{a0}'], decimal: ',', and: "con", money: money(["euro", "euros"], ["dólar", "dólares"], ["céntimo", "céntimos"]), words: spanish },
    Way { lang: "it", thousands: &['.'], decimal: ',', and: "e", money: money(["euro", "euro"], ["dollaro", "dollari"], ["centesimo", "centesimi"]), words: italian },
    Way { lang: "pt", thousands: &['.'], decimal: ',', and: "e", money: money(["euro", "euros"], ["dólar", "dólares"], ["centavo", "centavos"]), words: portuguese },
];

/// The words of `parts` that aren't empty, with spaces.
fn joined(parts: &[&str]) -> String {
    parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

fn english(n: u32) -> String {
    const UNDER: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    let rest = |n: u32| if n == 0 { String::new() } else { english(n) };
    match n {
        0..20 => UNDER[n as usize].into(),
        20..100 if n.is_multiple_of(10) => TENS[n as usize / 10].into(),
        20..100 => format!("{}-{}", TENS[n as usize / 10], UNDER[n as usize % 10]),
        100..1000 => joined(&[UNDER[n as usize / 100], "hundred", &rest(n % 100)]),
        _ => joined(&[&english(n / 1000), "thousand", &rest(n % 1000)]),
    }
}

// (Dutch and German write a number as one word. A voice loses its way in a
// long one, so here there is a space after the hundreds and the thousands.)
fn dutch(n: u32) -> String {
    const UNDER: [&str; 20] = ["nul", "een", "twee", "drie", "vier", "vijf", "zes", "zeven", "acht", "negen", "tien", "elf", "twaalf", "dertien", "veertien", "vijftien", "zestien", "zeventien", "achttien", "negentien"];
    const TENS: [&str; 10] = ["", "", "twintig", "dertig", "veertig", "vijftig", "zestig", "zeventig", "tachtig", "negentig"];
    let rest = |n: u32| if n == 0 { String::new() } else { dutch(n) };
    let one = |n: u32| if n == 1 { String::new() } else { dutch(n) };
    match n {
        0..20 => UNDER[n as usize].into(),
        20..100 => match n % 10 {
            0 => TENS[n as usize / 10].into(),
            ones => format!("{}{}{}", UNDER[ones as usize], if matches!(ones, 2 | 3) { "ën" } else { "en" }, TENS[n as usize / 10]),
        },
        100..1000 => joined(&[&format!("{}honderd", one(n / 100)), &rest(n % 100)]),
        // (“Vijftienhonderd”, but not “achtenveertighonderd zesendertig”: of
        // ten such amounts OpenAI's voice read four as another.)
        1100..2000 if n.is_multiple_of(100) => format!("{}honderd", dutch(n / 100)),
        _ => joined(&[&format!("{}duizend", one(n / 1000)), &rest(n % 1000)]),
    }
}

fn german(n: u32) -> String {
    const UNDER: [&str; 20] = ["null", "ein", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf", "dreizehn", "vierzehn", "fünfzehn", "sechzehn", "siebzehn", "achtzehn", "neunzehn"];
    const TENS: [&str; 10] = ["", "", "zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig", "neunzig"];
    let rest = |n: u32| if n == 0 { String::new() } else { german(n) };
    match n {
        0..20 => UNDER[n as usize].into(),
        20..100 => match n % 10 {
            0 => TENS[n as usize / 10].into(),
            ones => format!("{}und{}", UNDER[ones as usize], TENS[n as usize / 10]),
        },
        100..1000 => joined(&[&format!("{}hundert", UNDER[n as usize / 100]), &rest(n % 100)]),
        _ => joined(&[&format!("{}tausend", german(n / 1000)), &rest(n % 1000)]),
    }
}

fn french(n: u32) -> String {
    const UNDER: [&str; 17] = ["zéro", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze", "treize", "quatorze", "quinze", "seize"];
    const TENS: [&str; 7] = ["", "", "vingt", "trente", "quarante", "cinquante", "soixante"];
    // (“Quatre-vingts” and “deux cents” lose their s before another number.)
    fn say(n: u32, last: bool) -> String {
        match n {
            0..17 => UNDER[n as usize].into(),
            17..20 => format!("dix-{}", UNDER[n as usize - 10]),
            20..70 => match n % 10 {
                0 => TENS[n as usize / 10].into(),
                1 => format!("{} et un", TENS[n as usize / 10]),
                ones => format!("{}-{}", TENS[n as usize / 10], UNDER[ones as usize]),
            },
            71 => "soixante et onze".into(),
            70..80 => format!("soixante-{}", say(n - 60, true)),
            80 => if last { "quatre-vingts" } else { "quatre-vingt" }.into(),
            81..100 => format!("quatre-vingt-{}", say(n - 80, true)),
            100..1000 => {
                let (hundreds, rest) = (n / 100, n % 100);
                let count = if hundreds == 1 { "" } else { UNDER[hundreds as usize] };
                let cent = if hundreds > 1 && rest == 0 && last { "cents" } else { "cent" };
                joined(&[count, cent, &if rest == 0 { String::new() } else { say(rest, last) }])
            }
            _ => {
                let (thousands, rest) = (n / 1000, n % 1000);
                let count = if thousands == 1 { String::new() } else { say(thousands, false) };
                joined(&[&count, "mille", &if rest == 0 { String::new() } else { say(rest, last) }])
            }
        }
    }
    say(n, true)
}

fn spanish(n: u32) -> String {
    const UNDER: [&str; 30] = [
        "cero", "un", "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez", "once", "doce", "trece", "catorce", "quince", "dieciséis", "diecisiete", "dieciocho", "diecinueve", "veinte", "veintiún", "veintidós",
        "veintitrés", "veinticuatro", "veinticinco", "veintiséis", "veintisiete", "veintiocho", "veintinueve",
    ];
    const TENS: [&str; 10] = ["", "", "", "treinta", "cuarenta", "cincuenta", "sesenta", "setenta", "ochenta", "noventa"];
    const HUNDREDS: [&str; 10] = ["", "ciento", "doscientos", "trescientos", "cuatrocientos", "quinientos", "seiscientos", "setecientos", "ochocientos", "novecientos"];
    let rest = |n: u32| if n == 0 { String::new() } else { spanish(n) };
    match n {
        0..30 => UNDER[n as usize].into(),
        30..100 if n.is_multiple_of(10) => TENS[n as usize / 10].into(),
        30..100 => format!("{} y {}", TENS[n as usize / 10], UNDER[n as usize % 10]),
        100 => "cien".into(),
        101..1000 => joined(&[HUNDREDS[n as usize / 100], &rest(n % 100)]),
        1000..2000 => joined(&["mil", &rest(n % 1000)]),
        _ => joined(&[&spanish(n / 1000), "mil", &rest(n % 1000)]),
    }
}

fn italian(n: u32) -> String {
    const UNDER: [&str; 20] = ["zero", "uno", "due", "tre", "quattro", "cinque", "sei", "sette", "otto", "nove", "dieci", "undici", "dodici", "tredici", "quattordici", "quindici", "sedici", "diciassette", "diciotto", "diciannove"];
    const TENS: [&str; 10] = ["", "", "venti", "trenta", "quaranta", "cinquanta", "sessanta", "settanta", "ottanta", "novanta"];
    fn say(n: u32) -> String {
        match n {
            0..20 => UNDER[n as usize].into(),
            20..100 => {
                let tens = TENS[n as usize / 10];
                match n % 10 {
                    0 => tens.into(),
                    // (“Ventuno” and “ventotto”.)
                    ones @ (1 | 8) => format!("{}{}", &tens[..tens.len() - 1], UNDER[ones as usize]),
                    3 => format!("{tens}tré"),
                    ones => format!("{tens}{}", UNDER[ones as usize]),
                }
            }
            100..1000 => {
                let count = if n < 200 { "" } else { UNDER[n as usize / 100] };
                format!("{count}cento{}", if n.is_multiple_of(100) { String::new() } else { say(n % 100) })
            }
            _ => {
                let thousands = if n < 2000 { "mille".into() } else { format!("{}mila", say(n / 1000).replace("tré", "tre")) };
                format!("{thousands}{}", if n.is_multiple_of(1000) { String::new() } else { say(n % 1000) })
            }
        }
    }
    if n == 1 { "un".into() } else { say(n) }
}

fn portuguese(n: u32) -> String {
    const UNDER: [&str; 20] = ["zero", "um", "dois", "três", "quatro", "cinco", "seis", "sete", "oito", "nove", "dez", "onze", "doze", "treze", "quatorze", "quinze", "dezesseis", "dezessete", "dezoito", "dezenove"];
    const TENS: [&str; 10] = ["", "", "vinte", "trinta", "quarenta", "cinquenta", "sessenta", "setenta", "oitenta", "noventa"];
    const HUNDREDS: [&str; 10] = ["", "cento", "duzentos", "trezentos", "quatrocentos", "quinhentos", "seiscentos", "setecentos", "oitocentos", "novecentos"];
    match n {
        0..20 => UNDER[n as usize].into(),
        20..100 if n.is_multiple_of(10) => TENS[n as usize / 10].into(),
        20..100 => format!("{} e {}", TENS[n as usize / 10], UNDER[n as usize % 10]),
        100 => "cem".into(),
        101..1000 if n.is_multiple_of(100) => HUNDREDS[n as usize / 100].into(),
        101..1000 => format!("{} e {}", HUNDREDS[n as usize / 100], portuguese(n % 100)),
        _ => {
            let (thousands, rest) = (n / 1000, n % 1000);
            let count = if thousands == 1 { String::new() } else { portuguese(thousands) };
            // (“Mil e duzentos”, and “mil duzentos e quarenta”.)
            let and = if rest > 0 && (rest < 100 || rest.is_multiple_of(100)) { "e" } else { "" };
            joined(&[&count, "mil", and, &if rest == 0 { String::new() } else { portuguese(rest) }])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_said_in_words() {
        for (lang, text, said) in [
            ("en", "It costs €1,249, or $1.50 a day.", "It costs one thousand two hundred forty-nine euros, or one dollar and fifty cents a day."),
            ("en", "That is $1 and 0.75 dollars.", "That is one dollar and seventy-five cents."),
            ("nl", "Het is 1.249 euro. Of € 3,05.", "Het is duizend tweehonderd negenenveertig euro. Of drie euro en vijf cent."),
            ("nl", "Voor €1.500 of €4.836.", "Voor vijftienhonderd euro of vierduizend achthonderd zesendertig euro."),
            ("nl", "Het kost €22.060,- niet", "Het kost tweeëntwintigduizend zestig euro,- niet"),
            ("de", "Es kostet 1.249,50 €.", "Es kostet eintausend zweihundert neunundvierzig Euro und fünfzig Cent."),
            ("fr", "Cela coûte 1\u{202f}280 €, pas 80 euros.", "Cela coûte mille deux cent quatre-vingts euros, pas quatre-vingts euros."),
            ("es", "Cuesta 21.500 euros.", "Cuesta veintiún mil quinientos euros."),
            ("it", "Costa 1.283 euro e $2.", "Costa milleduecentoottantatré euro e due dollari."),
            ("pt", "Custa € 1.200 ou 1.249 euros.", "Custa mil e duzentos euros ou mil duzentos e quarenta e nove euros."),
        ] {
            assert_eq!(spoken(text, lang), said, "{lang}: {text}");
        }
    }

    /// Only what is plainly an amount: the rest is for the voice to read.
    #[test]
    fn other_figures_stay() {
        for (lang, text) in [
            ("en", "Version 1.249.3 of 31 December 2026, at 14:30."),
            ("en", "The 3 files are 1,249 kilobytes, 5% of all."),
            ("en", "Mike 2026.12.29-8 costs nothing. Call 555-0199."),
            ("en", "It is $1,249,000 or €3.999 or $20k."),
            ("nl", "Het is 1,249 euro."),
            ("ja", "1,249円です。€5"),
            ("nl", "€ en $ zijn tekens."),
            ("nl", "Kamer 12a, euro 5."),
        ] {
            assert_eq!(spoken(text, lang), text, "{lang}");
        }
    }
}
