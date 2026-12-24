use lol_auto_queue::data::Language;
use lol_auto_queue::engine::State;

#[derive(Clone, Copy)]
pub struct Text(pub Language);

impl Text {
    pub fn get(self, en: &'static str, es: &'static str) -> &'static str {
        match self.0 {
            Language::En => en,
            Language::Es => es,
        }
    }

    pub fn state(self, state: State) -> &'static str {
        match state {
            State::Inactive => self.get("Inactive", "Inactivo"),
            State::Searching => self.get("Searching", "Buscando"),
            State::WaitingToClick => self.get("Match found", "Partida encontrada"),
            State::Cooldown => {
                self.get("Waiting for the next match", "Esperando la próxima partida")
            }
            State::Calibrating { .. } => self.get("Calibrating", "Calibrando"),
        }
    }

    pub fn home(self) -> &'static str {
        self.get("Home", "Inicio")
    }

    pub fn settings(self) -> &'static str {
        self.get("Settings", "Ajustes")
    }

    pub fn detection(self) -> &'static str {
        self.get("Detection", "Detección")
    }
}
