#!/usr/bin/env python3
"""Gera data/seed/products.json de forma deterministica (stdlib apenas).

Dados ficticios. ASCII puro de proposito: evita diferencas de normalizacao
Unicode entre linguagens no tokenizer do contrato.

Uso: python3 -I tools/seed/generate_products.py [saida]
"""
import json
import random
import sys
from pathlib import Path

SEED = 20261215
PER_CATEGORY = 50

CATEGORIES = {
    "audio": {
        "nouns": ["headphones", "earbuds", "speaker", "soundbar", "microphone"],
        "tags": ["wireless", "bluetooth", "noise-cancelling", "bass", "portable", "studio"],
        "price": (4900, 189900),
    },
    "computers": {
        "nouns": ["laptop", "keyboard", "mouse", "monitor", "dock"],
        "tags": ["mechanical", "ergonomic", "usb-c", "4k", "gaming", "office"],
        "price": (2900, 899900),
    },
    "kitchen": {
        "nouns": ["blender", "kettle", "knife set", "frying pan", "coffee grinder"],
        "tags": ["stainless", "nonstick", "electric", "dishwasher-safe", "compact", "induction"],
        "price": (3900, 159900),
    },
    "outdoor": {
        "nouns": ["tent", "backpack", "sleeping bag", "headlamp", "water filter"],
        "tags": ["waterproof", "lightweight", "camping", "hiking", "trail", "insulated"],
        "price": (2900, 249900),
    },
    "fitness": {
        "nouns": ["yoga mat", "dumbbell set", "resistance band", "jump rope", "foam roller"],
        "tags": ["home-gym", "strength", "cardio", "recovery", "non-slip", "adjustable"],
        "price": (1900, 99900),
    },
    "books": {
        "nouns": ["cookbook", "novel", "field guide", "atlas", "workbook"],
        "tags": ["paperback", "hardcover", "illustrated", "bestseller", "travel", "learning"],
        "price": (1900, 19900),
    },
    "toys": {
        "nouns": ["puzzle", "building blocks", "board game", "kite", "robot kit"],
        "tags": ["educational", "family", "stem", "creative", "outdoor-play", "ages-8-plus"],
        "price": (1500, 59900),
    },
    "home": {
        "nouns": ["lamp", "rug", "throw blanket", "wall clock", "storage box"],
        "tags": ["cotton", "minimalist", "handmade", "led", "decor", "eco"],
        "price": (2500, 129900),
    },
    "garden": {
        "nouns": ["pruning shears", "planter", "hose", "seed kit", "compost bin"],
        "tags": ["organic", "drought-tolerant", "balcony", "durable", "beginner", "irrigation"],
        "price": (1500, 89900),
    },
    "pet": {
        "nouns": ["dog bed", "cat tree", "leash", "feeder", "chew toy"],
        "tags": ["dog", "cat", "washable", "automatic", "chew-proof", "travel"],
        "price": (1200, 69900),
    },
}

ADJECTIVES = [
    "Aurora", "Basalt", "Cedar", "Delta", "Ember", "Fjord", "Granite", "Harbor",
    "Indigo", "Juniper", "Kestrel", "Lumen", "Meridian", "Nimbus", "Orion",
    "Pioneer", "Quartz", "Ridge", "Summit", "Tidal", "Umber", "Vertex", "Willow",
]
QUALIFIERS = ["Pro", "Lite", "Max", "Mini", "Plus", "Classic", "Air", "One", "X", "S2"]
MATERIALS = ["aluminum", "bamboo", "recycled plastic", "steel", "cotton", "silicone", "oak", "nylon"]
USES = [
    "everyday use", "small apartments", "long trips", "beginners", "professionals",
    "weekend projects", "families", "rainy days", "quiet evenings", "busy mornings",
]


def build(rng: random.Random) -> list[dict]:
    items = []
    n = 0
    for category, spec in CATEGORIES.items():
        for _ in range(PER_CATEGORY):
            n += 1
            noun = rng.choice(spec["nouns"])
            name = f"{rng.choice(ADJECTIVES)} {noun.title()} {rng.choice(QUALIFIERS)}"
            tags = sorted(rng.sample(spec["tags"], k=rng.randint(2, 4)))
            material = rng.choice(MATERIALS)
            use = rng.choice(USES)
            lo, hi = spec["price"]
            # preco termina em 90 centavos, como varejo costuma fazer
            price = (rng.randint(lo, hi) // 100) * 100 + 90
            stock = 0 if rng.random() < 0.1 else rng.randint(1, 250)
            rating = round(rng.uniform(2.5, 5.0), 1)
            description = (
                f"A {', '.join(tags[:2])} {noun} made of {material}, "
                f"designed for {use}."
            )
            items.append(
                {
                    "id": f"p-{n:04d}",
                    "name": name,
                    "category": category,
                    "description": description,
                    "tags": tags,
                    "price_cents": price,
                    "currency": "BRL",
                    "stock": stock,
                    "rating": rating,
                }
            )
    return items


def main() -> None:
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[2] / "data/seed/products.json"
    items = build(random.Random(SEED))
    for it in items:  # garante o contrato ASCII
        json.dumps(it).encode("ascii")
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(items, indent=2) + "\n", encoding="ascii")
    print(f"{len(items)} produtos -> {out}")


if __name__ == "__main__":
    main()
