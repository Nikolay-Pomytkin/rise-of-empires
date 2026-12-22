"""Mountain resource nodes, with alpine ridges and desert sandstone crags."""

import alpine


def mountain(variant, biome="temperate"):
    """Peak index within a biome's rock family."""
    if biome not in ("temperate", "winter", "desert"):
        raise ValueError(f"Unknown mountain biome {biome}")
    return alpine.mountain(variant, winter=biome == "winter", desert=biome == "desert")
