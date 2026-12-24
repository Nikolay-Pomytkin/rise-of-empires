# Rise of Empires ideas after 0.12.0

These are candidates for 0.13.0 and beyond. Release scope is still open. The suggested order is audio, city planning, then smarter opponents, with web performance measurements running alongside them.

## Shortlist

| Priority | Idea | Estimated effort | What players would notice |
| --- | --- | --- | --- |
| 1 | Sound and music | Large | Hear nearby workshops, markets, construction and harbors. Distinguish footsteps, cavalry, arrows, artillery and collapsing buildings. Add subtle selection and order cues, distinct alerts for attacks, completed research and age advances, and music that changes with the era and combat. Scale the mix with camera position and zoom and limit overlapping sounds. |
| 2 | City planning | Medium | Before placing a building, see its road connection, affected workplaces, expected income, worker slots and whether it would grow the city. A city overview could summarize local production, employment and opportunities for growth. |
| 3 | Smarter opponents | Large | Face raids on exposed workplaces, flanking maneuvers, retreats, coordinated naval invasions and defenses at chokepoints. Give expansionists, isolationists, merchants and warmongers distinct strategies. |
| 4 | Research planning | Small | A building now shows its research in pictures, with the whole tree a click away. The tree could also plan ahead: pick a step far along a line, and everything on the way to it is ordered as soon as it can be. |
| 5 | Web performance and loading | Medium | Measure time to the first playable frame with a cold and warm cache, download size across a match and frame times in busy late-game scenes. Use the [WebGL2 checks](visual-roadmap.md#webgl2-checks-alongside-the-art-work) to identify bottlenecks. |
| 6 | Minimap | Small | The menu now has most of the lower HUD's room, with names and prices on its buttons, and the selection is a small box beside it. The minimap kept its frame and size. See whether it should change to match. |

## Longer-term ideas

- **Diplomacy** could let empires form alliances, negotiate peace, pay tribute, sign trade agreements and declare war.
- **Unique national units** could include samurai, Roman legionaries, English longbowmen and Ottoman Janissaries.
- **Supply lines** could give defenders a way to disrupt armies operating deep in enemy territory.
- **Map editor** tools would let players create and share maps and scenarios.
- **Historical scenarios** could combine handcrafted starting positions, asymmetric matchups and specific objectives.
- **Teams and cooperative multiplayer** could add shared vision, allied victories, resource transfers and coordinated AI allies.
- **Maps in the match history**: a match's last screen plays back how the borders moved. The match history could keep that map for every match, and a player could share it.

## Deferred

Leave weather effects and strategic zoom for a later discussion. The [visual roadmap](visual-roadmap.md) tracks the existing art and interface work.
