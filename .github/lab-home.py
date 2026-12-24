"""A player's folder to walk through the game with: the settings, and forty saves with long names. Nobody's real one."""
import os, sys
home = sys.argv[1]
config, data = os.path.join(home, ".config/rise-rts"), os.path.join(home, ".local/share/rise-rts/saves")
os.makedirs(config, exist_ok=True); os.makedirs(data, exist_ok=True)
open(os.path.join(config, "settings.ron"), "w").write("""(
    tutorial_offered: true,
    share_usage: false,
    match_history: false,
    check_for_updates: false,
    muted: true,
    show_tips: false,
    show_hints: false,
    day_night_cycle: false,
    map_resolution: Sharp,
)
""")
rulers = [("Japanese Shogunate", "Tokugawa Ieyasu"), ("Greek City-States", "Alexander"), ("British Empire", "Elizabeth I"),
          ("Chinese Empire", "Qin Shi Huang"), ("Korean Kingdom", "Yi Sun-sin"), ("Spanish Empire", "Philip II"), ("Roman Empire", "Julius Caesar")]
ages = ["Classical Age", "Medieval Age", "Gunpowder Age", "Enlightenment Age", "Industrial Age", "Modern Age", "Information Age"]
maps = ["Islands", "EastWest", "NorthSouth", "Riverlands", "InlandSea", "TwinBays"]
levels = ["Easy", "Medium", "Hard"]
names = ["Before the last assault on Kyoto and Osaka", "Quick Save", "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW"[:40], "a"]
import time
now = int(time.time())
for i in range(40):
    name = names[i][:40] if i < len(names) else f"Save {i - 3}"
    empire, leader = rulers[i % len(rulers)]
    key = "".join(c.lower() if c.isalnum() else "-" for c in name).strip("-")
    while "--" in key: key = key.replace("--", "-")
    header = (f'(format:{2 if i == 5 else 1},name:"{name}",saved_at:{now - i * i * 4000 - 30},version:"0.14.0",empire:"{empire}",leader:"{leader}",'
              f'age:"{ages[i % len(ages)]}",map:{maps[i % len(maps)]},opponents:{i % 8},difficulty:{levels[i % 3]},played_seconds:{i * 977 % 21000})')
    open(os.path.join(data, key + ".save"), "w").write(header + "\nAAAA")
