//! I numeri come si dicono. La voce legge «1249» come capita e il modello, a scriverlo in lettere, a volte
//! sbaglia: qui il conto è esatto.

const UNITA: [&str; 20] = ["", "uno", "due", "tre", "quattro", "cinque", "sei", "sette", "otto", "nove", "dieci", "undici", "dodici", "tredici", "quattordici", "quindici", "sedici", "diciassette", "diciotto", "diciannove"];
const DECINE: [&str; 10] = ["", "", "venti", "trenta", "quaranta", "cinquanta", "sessanta", "settanta", "ottanta", "novanta"];

fn sotto_mille(n: u64) -> String {
    let (centinaia, resto) = (n / 100, (n % 100) as usize);
    let coda = if resto < 20 {
        UNITA[resto].to_owned()
    } else {
        let decina = DECINE[resto / 10];
        // Ventuno e ventotto perdono la vocale.
        let decina = if [1, 8].contains(&(resto % 10)) { &decina[..decina.len() - 1] } else { decina };
        format!("{decina}{}", UNITA[resto % 10])
    };
    // Centotto e centottanta: una o sola.
    let cento = if coda.starts_with("ott") { "cent" } else { "cento" };
    match centinaia {
        0 => coda,
        1 => format!("{cento}{coda}"),
        c => format!("{}{cento}{coda}", UNITA[c as usize]),
    }
}

/// Lo spazio dopo le migliaia non cambia come si dice e aiuta la voce.
fn in_lettere(n: u64) -> String {
    let mut pezzi = Vec::new();
    for (peso, uno, molti) in [(1_000_000_000, "un miliardo", "miliardi"), (1_000_000, "un milione", "milioni")] {
        match n / peso % 1000 {
            0 => {}
            1 => pezzi.push(uno.to_owned()),
            quanti => {
                let detto = sotto_mille(quanti);
                // Ventun milioni, non ventuno.
                pezzi.push(format!("{} {molti}", if quanti % 10 == 1 && quanti % 100 != 11 { &detto[..detto.len() - 1] } else { &detto }));
            }
        }
    }
    match n / 1000 % 1000 {
        0 => {}
        1 => pezzi.push("mille".to_owned()),
        quanti => pezzi.push(format!("{}mila", sotto_mille(quanti))),
    }
    if n % 1000 > 0 {
        pezzi.push(sotto_mille(n % 1000));
    }
    if pezzi.is_empty() { "zero".to_owned() } else { pezzi.join(" ") }
}

/// «10.080» è un numero intero, «3.5» no.
fn intero(cifre: &str) -> Option<u64> {
    let gruppi: Vec<&str> = cifre.split('.').collect();
    let migliaia = gruppi.len() == 1 || (1..=3).contains(&gruppi[0].len()) && gruppi[1..].iter().all(|g| g.len() == 3);
    let unite = gruppi.concat();
    // Uno zero davanti è un prefisso o un codice. «1» da solo è «un» o «una»: lo sa la voce.
    (migliaia && unite.len() <= 12 && !(unite.starts_with('0') && unite.len() > 1) && unite != "1").then(|| unite.parse().ok()).flatten()
}

/// Una frase con i numeri interi scritti come si dicono. Orari, versioni, decimali e sigle restano come sono.
pub fn a_voce(testo: &str) -> String {
    let c: Vec<char> = testo.chars().collect();
    let (mut esce, mut i) = (String::with_capacity(testo.len() + 32), 0);
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            esce.push(c[i]);
            i += 1;
            continue;
        }
        let da = i;
        while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit)) {
            i += 1;
        }
        let cifre: String = c[da..i].iter().collect();
        let prima = da.checked_sub(1).map(|p| c[p]);
        let libero = prima.is_none_or(|p| !p.is_alphanumeric() && !".,:/-_+".contains(p));
        let attaccato = c.get(i).is_some_and(|d| d.is_alphanumeric() || "°ªº/-_+".contains(*d) || ",:".contains(*d) && c.get(i + 1).is_some_and(char::is_ascii_digit));
        match intero(&cifre).filter(|_| libero && !attaccato) {
            None => esce.push_str(&cifre),
            Some(n) => {
                esce.push_str(&in_lettere(n));
                let resto: String = c[i..].iter().take(4).collect();
                if let Some(simbolo) = [('%', " per cento"), ('€', " euro"), ('$', " dollari")].iter().find(|(s, _)| resto.trim_start().starts_with(*s)) {
                    esce.push_str(simbolo.1);
                    i += resto.chars().position(|x| x == simbolo.0).unwrap_or(0) + 1;
                } else if n > 0 && n % 1_000_000 == 0 && resto.starts_with(' ') && resto.chars().nth(1).is_some_and(char::is_alphabetic) && !resto.starts_with(" di ") {
                    esce.push_str(" di");
                }
            }
        }
    }
    esce
}

#[cfg(test)]
mod tests {
    use super::a_voce;

    #[test]
    fn i_numeri_si_dicono_giusti() {
        for (scritto, detto) in [
            ("Una settimana ha 10080 minuti.", "Una settimana ha diecimila ottanta minuti."),
            ("Una settimana ha 10.080 minuti.", "Una settimana ha diecimila ottanta minuti."),
            ("Il volo costa 1249 euro.", "Il volo costa mille duecentoquarantanove euro."),
            ("Costa 385000 euro, o 1249€.", "Costa trecentottantacinquemila euro, o mille duecentoquarantanove euro."),
            ("Sono 2750000 abitanti.", "Sono due milioni settecentocinquantamila abitanti."),
            ("Vale 3000000 euro.", "Vale tre milioni di euro."),
            ("Vale 21000000 di euro.", "Vale ventun milioni di euro."),
            ("Nel 2027 cresce del 18%.", "Nel duemila ventisette cresce del diciotto per cento."),
            ("Un iPhone 18 Pro con 101 foto, 28 video e 111 note.", "Un iPhone diciotto Pro con centouno foto, ventotto video e centoundici note."),
            ("In tutto 1000, anzi 0.", "In tutto mille, anzi zero."),
            ("Sono 1111111111.", "Sono un miliardo centoundici milioni centoundicimila centoundici."),
        ] {
            assert_eq!(a_voce(scritto), detto);
        }
        for uguale in ["Ci vediamo alle 10:30.", "La versione 3.5 e la 0.8.10.", "Con S3 Pro e M1.", "Pesa 4,5 chili.", "Chiama lo 0612345.", "C'è 1 file.", "Il 2026-2027.", "Fa 30°.", "Niente numeri, è così."] {
            assert_eq!(a_voce(uguale), uguale);
        }
    }
}
