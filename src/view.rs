//! What the tray and the window show, independent of any UI library.

use crate::model::Status;
use crate::signal::Headset;

pub fn status_text(s: &Status) -> &'static str {
    match (s.receiver, s.headset) {
        (false, _) => "receptor não encontrado",
        (true, None) => "aguardando sinal",
        (true, Some(Headset::On)) => "ligado",
        (true, Some(Headset::Off)) => "desligado",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_texts() {
        let s = |headset, receiver| Status { headset, receiver, error: None };
        assert_eq!(status_text(&s(Some(Headset::On), true)), "ligado");
        assert_eq!(status_text(&s(Some(Headset::Off), true)), "desligado");
        assert_eq!(status_text(&s(None, true)), "aguardando sinal");
        assert_eq!(status_text(&s(None, false)), "receptor não encontrado");
    }
}
