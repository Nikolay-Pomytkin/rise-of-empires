//! Lobbies: where players gather before a match.

use serde::{Deserialize, Serialize};
use shared::{AiDifficulty, EmpireId, LeaderId, MapKind, PlayerId, VictoryCondition};

/// Most characters in a player's or a lobby's name. Servers trim longer ones.
pub const MAX_NAME_CHARS: usize = 24;

/// Characters in a lobby code.
pub const LOBBY_CODE_CHARS: usize = 5;

/// The letters and digits a lobby code is made of. It leaves out the ones
/// easily mistaken for each other when read aloud or typed: 0/O, 1/I/L.
pub const LOBBY_CODE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// The short code players share to join a lobby.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LobbyCode(pub String);

impl LobbyCode {
    /// Read a code as a player typed it: surrounding space is dropped and
    /// case is ignored. `None` if it could not be a lobby code.
    pub fn parse(text: &str) -> Option<Self> {
        let code = text.trim().to_ascii_uppercase();
        let valid = code.len() == LOBBY_CODE_CHARS
            && code.bytes().all(|byte| LOBBY_CODE_ALPHABET.contains(&byte));
        valid.then_some(Self(code))
    }
}

impl std::fmt::Display for LobbyCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A secret the server gives each connection. Presenting it again after a
/// dropped connection takes back the same seat.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionToken(pub u128);

impl std::fmt::Debug for SessionToken {
    // Kept out of logs: whoever holds it can take the seat.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionToken(..)")
    }
}

/// What the host chooses for the match. The human players are whoever is
/// seated when the match starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbySettings {
    pub map: MapKind,
    /// Computer opponents. The server lowers it to the seats left free.
    pub ai_opponents: u8,
    /// Difficulty of every computer opponent.
    pub difficulty: AiDifficulty,
    /// How the match is won.
    pub victory: VictoryCondition,
    /// Whether buildings ask for what they require
    /// (`SkirmishSetup::requirements`). On unless the host switches it off.
    pub requirements: bool,
    /// Whether the match has goals (`SkirmishSetup::goals`). On unless the
    /// host switches them off.
    pub goals: bool,
}

impl Default for LobbySettings {
    fn default() -> Self {
        Self {
            map: MapKind::default(),
            ai_opponents: 0,
            difficulty: AiDifficulty::default(),
            victory: VictoryCondition::default(),
            requirements: true,
            goals: true,
        }
    }
}

/// What a player chooses for their own seat. Presentation only: the
/// simulation does not apply empires yet.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SeatChoice {
    pub empire: Option<EmpireId>,
    pub leader: Option<LeaderId>,
    /// Index into the client's player colours.
    pub colour: u8,
}

/// One human player in a lobby or a match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatInfo {
    /// The player's id in the simulation. In a lobby it is the seat's place
    /// in line, and changes when someone ahead leaves; once the match starts
    /// it is fixed.
    pub player: PlayerId,
    pub name: String,
    pub choice: SeatChoice,
    /// False while the player's connection is down and their seat is held.
    pub connected: bool,
}

/// A lobby as its members see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyInfo {
    pub code: LobbyCode,
    pub name: String,
    /// Whether the lobby is in the public list.
    pub public: bool,
    /// The player who changes the settings and starts the match.
    pub host: PlayerId,
    /// The human players, in player order.
    pub seats: Vec<SeatInfo>,
    pub settings: LobbySettings,
    pub in_match: bool,
}

/// A lobby as the public list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbySummary {
    pub code: LobbyCode,
    pub name: String,
    pub host_name: String,
    pub humans: u8,
    pub ai_opponents: u8,
    pub map: MapKind,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_read_as_typed() {
        assert_eq!(
            LobbyCode::parse(" abc23 "),
            Some(LobbyCode("ABC23".to_string()))
        );
        assert_eq!(LobbyCode::parse("ABC2"), None);
        assert_eq!(LobbyCode::parse("ABC2O"), None);
        assert_eq!(LobbyCode::parse("ABC2!"), None);
    }

    #[test]
    fn a_token_is_not_printed() {
        let text = format!("{:?}", SessionToken(123456789));
        assert!(!text.contains("123456789"), "{text}");
    }
}
