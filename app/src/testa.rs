//! Le decisioni del motore. Quello che si può scegliere leggendo lo schermo non aspetta un modello:
//! «clicca su Iscriviti» trova il pulsante con quel nome in pochi millisecondi.

use anyhow::{Context, Result};
use async_trait::async_trait;
use buadive_core::italian::{likeness, plain};
use reflexdesk::engine::{Brain, Network, Session, Understood};
use reflexdesk::model::{Frame, Lane, Pick, Step, Target, Usage};
use reflexdesk::workflow::PlanningContext;
use std::sync::Arc;
use tokio::sync::Notify;

#[derive(Default)]
pub struct Testa {
    /// Suona quando Decision 2 non ha risposto e ha scelto Claude al suo posto.
    pub caduta: Arc<Notify>,
}

/// Parole che accompagnano il nome di un controllo senza farne parte.
const CONTORNO: &[&str] = &[
    "on", "the", "button", "link", "icon", "tab", "item", "labeled", "named", "called", "su", "sul", "sulla", "sullo", "sull", "il", "lo", "la", "l", "pulsante", "bottone", "tasto", "scheda",
    "voce", "icona",
];

/// Il nome del controllo in «Click “Iscriviti”» o «Click on the Iscriviti button».
fn nome(compito: &str) -> Option<String> {
    let compito = compito.trim();
    let resto = ["click ", "tap ", "press "].iter().find_map(|v| compito.get(..v.len()).filter(|p| p.eq_ignore_ascii_case(v)).map(|_| &compito[v.len()..]))?;
    if let Some((_, dopo)) = resto.split_once(['"', '“', '«']) {
        return dopo.split(['"', '”', '»']).next().map(plain).filter(|n| !n.is_empty());
    }
    let tutto = plain(resto);
    let mut parole: Vec<&str> = tutto.split(' ').collect();
    while parole.len() > 1 && CONTORNO.contains(&parole[0]) {
        parole.remove(0);
    }
    while parole.len() > 1 && CONTORNO.contains(parole.last()?) {
        parole.pop();
    }
    Some(parole.join(" ")).filter(|n| !n.is_empty())
}

/// Il campo in cui scrivere, dal nome in «Type in "Messaggio"». Se nella finestra ce n'è uno solo è lui.
fn campo<'a>(passo: &Step, schermo: &'a Frame) -> Option<&'a Target> {
    let nome = plain(passo.goal.strip_prefix("Type in \"")?.trim_end_matches('"'));
    let campi: Vec<&Target> = schermo.targets.iter().filter(|t| t.editable && !t.protected && t.rect.valid()).collect();
    let mut voti: Vec<(f32, &Target)> = campi.iter().map(|t| {
        let scritto = plain(&t.label);
        // «Messaggio» è anche «Scrivi un messaggio a Marco».
        let dentro = nome.len() >= 4 && format!(" {scritto} ").contains(&format!(" {nome} "));
        (if dentro { somiglia(&nome, t).max(0.9) } else { somiglia(&nome, t) }, *t)
    }).filter(|(v, _)| *v >= 0.8).collect();
    voti.sort_by(|a, b| b.0.total_cmp(&a.0));
    match voti.as_slice() {
        [] => {
            // «Messaggio» o «campo» detto per l'unica casella della finestra. Un nome preciso che non
            // c'è, come «oggetto», non autorizza a scrivere altrove.
            let generico = ["messaggio", "message", "campo", "casella", "testo", "text", "casella di testo", "campo di testo"].contains(&nome.as_str());
            let altro = |t: &Target| ["indirizz", "address", "cerca", "search", "ricerca"].iter().any(|p| plain(&t.label).contains(p));
            if let [solo] = campi.as_slice() && generico && !altro(solo) { Some(solo) } else { None }
        }
        [(_, solo)] => Some(solo),
        [(primo, t), (secondo, _), ..] => (primo - secondo > 0.05).then_some(t),
    }
}

fn somiglia(nome: &str, controllo: &Target) -> f32 {
    let scritto = plain(&controllo.label);
    if scritto.is_empty() {
        return 0.0;
    }
    if scritto == nome {
        return 1.0;
    }
    let mut voti = likeness(nome, &scritto);
    // Un nome in mezzo a un'etichetta più lunga può essere tutt'altro: «Elimina meteo roma dalla
    // cronologia» non è «meteo roma». Lì decide il modello, che vede lo schermo.
    if scritto.starts_with(&format!("{nome} ")) {
        voti = voti.max(0.93);
    }
    voti
}

/// Il solo controllo con quel nome, o niente quando non c'è o ce ne sono di uguali in punti diversi.
fn trova<'a>(nome: &str, schermo: &'a Frame) -> Option<&'a Target> {
    let mut voti: Vec<(f32, &Target)> = schermo.targets.iter().filter(|t| !t.protected && t.rect.valid()).map(|t| (somiglia(nome, t), t)).filter(|(v, _)| *v >= 0.80).collect();
    voti.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (voto, primo) = *voti.first()?;
    // Un'icona dentro un link ha lo stesso nome e sta nello stesso punto: non è un'alternativa.
    let primo = voti.iter().take_while(|(v, _)| voto - v < 0.01).map(|(_, t)| *t).find(|t| t.is_button_or_link()).unwrap_or(primo);
    // Miniatura e titolo di un video sono due link con lo stesso nome lungo: portano nello stesso posto.
    let stessa_meta = |t: &Target| t.label == primo.label && t.role == primo.role && t.role.contains("ink") && t.label.split_whitespace().count() >= 3;
    let altrove = |t: &Target| !stessa_meta(t) && (!primo.is_button_or_link() || t.is_button_or_link()) && !t.rect.contains(primo.rect.center()) && !primo.rect.contains(t.rect.center());
    (!voti.iter().skip(1).any(|(v, t)| voto - v < 0.06 && altrove(t))).then_some(primo)
}

fn certo(t: &Target) -> Pick {
    Pick { choice: t.id.clone(), confidence: 0.95, external: 0.0, injection: 0.0, previous: 1.0, clarity: 2.0, usage: Usage::default(), model: "planner".into() }
}

#[async_trait]
impl Brain for Testa {
    /// Qui arrivano solo ordini da eseguire sullo schermo: le domande restano al cervello.
    async fn understand(&self, _: &Session<'_>, _: &str, _: &PlanningContext) -> Option<Understood> {
        Some(Understood { lane: Some((Lane::DesktopReflex, true)), intent: "desktop".into(), confidence: 1.0, canonical: None })
    }

    async fn route(&self, c: &Session<'_>, compito: &str, contesto: &PlanningContext) -> Result<(Lane, bool)> {
        let (corsia, piano) = Network.route(c, compito, contesto).await?;
        Ok(if corsia == Lane::DesktopReflex { (corsia, piano) } else { (Lane::DesktopReflex, true) })
    }

    async fn route_with_screen(&self, c: &Session<'_>, compito: &str, contesto: &PlanningContext, schermo: &Frame) -> Result<(Lane, bool)> {
        let (corsia, piano) = Network.route_with_screen(c, compito, contesto, schermo).await?;
        Ok(if corsia == Lane::DesktopReflex { (corsia, piano) } else { (Lane::DesktopReflex, true) })
    }

    async fn plan(&self, c: &Session<'_>, compito: &str, schermo: &Frame, contesto: &PlanningContext) -> Result<Vec<Step>> {
        Network.plan(c, compito, schermo, contesto).await
    }

    async fn choose(&self, c: &Session<'_>, schermo: &Frame, passo: &Step, prima: Option<&str>, a_fondo: bool) -> Result<Pick> {
        // Il riquadro aperto si vede da qui: non serve chiederlo a un modello.
        if let Some(fatto) = passo.goal.strip_prefix("Observe only. Verify this completed goal: ").and_then(|g| g.strip_prefix("Click \"Rispondi\" below \"")?.strip_suffix('"'))
            && crate::elenco::riquadro_di(schermo, fatto).is_some()
        {
            return Ok(Pick { choice: "step_complete".into(), ..certo(&Target::default()) });
        }
        // Il pulsante l'ha nominato l'utente, è stato premuto e lo schermo è cambiato: chi conversa lo
        // riguarda comunque, e chiederlo prima a un modello costa due secondi a ogni clic.
        if let Some(premuto) = passo.goal.strip_prefix("Observe only. Verify this completed goal: ").and_then(nome)
            && prima.is_some_and(|p| { let p = plain(p); p == premuto || p.starts_with(&format!("{premuto} ")) || likeness(&premuto, &p) >= 0.85 })
        {
            return Ok(Pick { choice: "step_complete".into(), ..certo(&Target::default()) });
        }
        // Il «Mi piace» di un commento ha un nome più lungo di quello dell'ordine.
        if passo.goal.starts_with("Observe only. Verify this completed goal: Click \"Mi piace\" below \"") && prima.is_some_and(crate::elenco::e_mi_piace) {
            return Ok(Pick { choice: "step_complete".into(), ..certo(&Target::default()) });
        }
        if let Some(preciso) = crate::elenco::rispondi_scelto(&passo.goal, schermo).or_else(|| crate::elenco::mi_piace_scelto(&passo.goal, schermo)).or_else(|| crate::elenco::numerato(&passo.goal, schermo)) {
            let t = preciso.context("Missing or ambiguous control")?;
            return Ok(certo(t));
        }
        if passo.text.is_some() && let Some(nome) = passo.goal.strip_prefix("Type in \"reply to ").and_then(|n| n.strip_suffix('"')) {
            return Ok(certo(crate::elenco::riquadro_di(schermo, nome).context("Missing or ambiguous control")?));
        }
        let scelto = if passo.text.is_some() { campo(passo, schermo) } else { nome(&passo.goal).and_then(|n| trova(&n, schermo)) };
        if !a_fondo && let Some(t) = scelto {
            return Ok(certo(t));
        }
        let scelta = Network.choose(c, schermo, passo, prima, a_fondo).await?;
        if scelta.model == reflexdesk::decision::FALLBACK_MODEL {
            self.caduta.notify_one();
        }
        Ok(scelta)
    }

    /// Nei lavori a più passi Decision 2 e Claude partono insieme: se il primo riconosce il
    /// controllo che viene dopo, non si aspetta il secondo. Spento, non chiede niente.
    async fn next_target(&self, c: &Session<'_>, compito: &str, fatti: &[String], schermo: &Frame) -> Result<Option<Pick>> {
        let scelta = Network.next_target(c, compito, fatti, schermo).await;
        // Interrogato e muto: si spegne subito, invece di far aspettare ogni passo.
        if c.decides("suggest") && !matches!(scelta, Ok(Some(_))) {
            self.caduta.notify_one();
        }
        scelta
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reflexdesk::model::Rect;

    fn controllo(id: &str, label: &str, x: f64) -> Target {
        Target { id: id.into(), role: "AXButton".into(), label: label.into(), rect: Rect { x, y: 10.0, w: 40.0, h: 20.0 }, ..Target::default() }
    }

    #[test]
    fn il_nome_del_pulsante_si_legge_dalla_frase() {
        for frase in ["Click Iscriviti", "Click \"Iscriviti\"", "click on the Iscriviti button", "Click “Iscriviti” in the page"] {
            assert_eq!(nome(frase).as_deref(), Some("iscriviti"), "{frase}");
        }
        assert_eq!(nome("Scroll down"), None);
    }

    #[test]
    fn si_scrive_nel_campo_nominato() {
        let scrive = |id: &str, label: &str| Target { role: "AXTextField".into(), editable: true, ..controllo(id, label, 0.0) };
        let passo = |campo: &str| Step { text: Some("ciao".into()), ..Step::new(format!("Type in \"{campo}\"")) };
        let mut schermo = Frame::default();
        schermo.targets = vec![controllo("z", "Messaggio", 0.0), scrive("a", "Cerca o avvia una nuova chat")];
        assert!(campo(&passo("Messaggio"), &schermo).is_none(), "un messaggio non va nella ricerca");
        schermo.targets[1].label = "Commento".into();
        assert_eq!(campo(&passo("Messaggio"), &schermo).unwrap().id, "a", "l'unico campo della finestra");
        assert!(campo(&passo("Oggetto"), &schermo).is_none());
        schermo.targets[1].label = "Cerca o avvia una nuova chat".into();
        schermo.targets.push(scrive("b", "Scrivi un messaggio a Marco"));
        assert_eq!(campo(&passo("messaggio"), &schermo).unwrap().id, "b");
        assert_eq!(campo(&passo("Cerca"), &schermo).unwrap().id, "a");
        assert!(campo(&passo("Oggetto"), &schermo).is_none(), "due campi e nessuno con quel nome");
    }

    #[test]
    fn si_clicca_da_soli_solo_se_il_nome_e_uno() {
        let mut schermo = Frame::default();
        schermo.targets = vec![controllo("a", "Iscriviti", 0.0), controllo("b", "Condividi", 100.0), controllo("c", "Home", 200.0)];
        assert_eq!(trova("iscriviti", &schermo).unwrap().id, "a");
        assert_eq!(trova("condivido", &schermo).unwrap().id, "b", "una lettera sentita male");
        assert!(trova("salva", &schermo).is_none());
        schermo.targets.push(controllo("z", "Elimina meteo roma dalla cronologia", 300.0));
        assert!(trova("meteo roma", &schermo).is_none(), "il nome in mezzo a un altro pulsante");
        schermo.targets.push(controllo("d", "Iscriviti", 400.0));
        assert!(trova("iscriviti", &schermo).is_none(), "due pulsanti uguali: decide il modello");
        let link = |id: &str, x: f64| Target { role: "AXLink".into(), ..controllo(id, "Come nasce un vulcano 8 minuti", x) };
        schermo.targets.extend([link("e", 500.0), link("f", 900.0)]);
        assert_eq!(trova("come nasce un vulcano 8 minuti", &schermo).unwrap().id, "e", "miniatura e titolo");
        schermo.targets[4].rect.x = 4.0;
        assert_eq!(trova("iscriviti", &schermo).unwrap().id, "a", "uno dentro l'altro è lo stesso");
    }
}
