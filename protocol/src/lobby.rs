//! Lobbies: where players gather before a match.

use serde::{Deserialize, Serialize};
use shared::{AiDifficulty, EmpireId, LeaderId, MapKind, Opening, PlayerId, VictoryCondition};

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
    pub opening: Opening,
    /// Computer opponents. The server lowers it to the seats left free.
    pub ai_opponents: u8,
    /// Difficulty of every computer opponent.
    pub difficulty: AiDifficulty,
    /// How the match is won.
    pub victory: VictoryCondition,
    #[serde(default)]
    pub rules: shared::MatchRules,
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
            opening: Opening::Random,
            ai_opponents: 0,
            difficulty: AiDifficulty::default(),
            victory: VictoryCondition::default(),
            rules: shared::MatchRules::default(),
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

/// Colours a player may wear: the client's palette (`render::TEAM_RGB`).
pub const COLOURS: u8 = 8;

/// The colour each player of a match wears, by player index: the humans'
/// own choices, then what is left of the palette for the computer
/// opponents. Each client works it out for itself, and the server for the
/// match's history, so all of them agree.
pub fn match_colours(humans: &[SeatInfo]) -> [u8; 8] {
    let palette = COLOURS;
    let mut colours: Vec<u8> = Vec::with_capacity(8);
    for index in 0..8u8 {
        let chosen = humans
            .iter()
            .find(|seat| seat.player.0 == index + 1)
            .map(|seat| seat.choice.colour % palette)
            .filter(|colour| !colours.contains(colour));
        let free = || {
            (0..palette).find(|colour| {
                !colours.contains(colour)
                    && humans
                        .iter()
                        .all(|seat| seat.choice.colour % palette != *colour)
            })
        };
        let any = || (0..palette).find(|colour| !colours.contains(colour));
        let colour = chosen.or_else(free).or_else(any).unwrap_or(index % palette);
        colours.push(colour);
    }
    let mut out = [0; 8];
    out.copy_from_slice(&colours);
    out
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
    pub opening: Opening,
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

    fn seat(player: u8, colour: u8) -> SeatInfo {
        SeatInfo {
            player: PlayerId(player),
            name: format!("Player {player}"),
            choice: SeatChoice {
                colour,
                ..SeatChoice::default()
            },
            connected: true,
        }
    }

    #[test]
    fn everyone_wears_a_colour_of_their_own() {
        // Two humans chose red and blue; the six after them are computers.
        let colours = match_colours(&[seat(1, 1), seat(2, 0)]);
        assert_eq!(&colours[..2], &[1, 0]);
        let mut all = colours.to_vec();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 8, "{colours:?}");

        // A server that let two humans share a colour still gets eight.
        let colours = match_colours(&[seat(1, 3), seat(2, 3)]);
        assert_eq!(colours[0], 3);
        let mut all = colours.to_vec();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 8, "{colours:?}");
    }

    #[test]
    fn a_token_is_not_printed() {
        let text = format!("{:?}", SessionToken(123456789));
        assert!(!text.contains("123456789"), "{text}");
    }
}
