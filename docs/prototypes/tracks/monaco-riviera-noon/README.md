# Circuit de Monaco: Riviera Azure Noon

**Status:** `concept`

![Circuit de Monaco Riviera Azure Noon](./concept.jpg)

## Concept Summary

A ~1.9 km GT3 Cup scale rendition of **Circuit de Monaco** paired with the **Riviera Azure Noon** (`RivieraAzureNoon`) atmosphere: blazing Mediterranean high-noon sunshine, sparkling turquoise-cobalt harbor water, and stark street-canyon contrast.

## Driving Layout & Signature Corners

- **Sainte Devote & Beau Rivage:** Tight Turn 1 right-hander climbing uphill toward Casino Square.
- **Mirabeau & Fairmont Hairpin:** Steep downhill braking into the tightest low-speed hairpin on the calendar.
- **Portier & Monaco Tunnel:** Fast right-hander plunging into the curved, LED-lit harbor tunnel.
- **Nouvelle Chicane, Swimming Pool & Rascasse:** Explosive tunnel exit into heavy chicane braking alongside the yacht harbor, followed by the technical Swimming Pool esses and Rascasse.

## Graphical Effects Breakdown

- **Animated WESL Harbor Water:** Dedicated coastal water shader along the port and Swimming Pool sections with animated wave normals, turquoise-cobalt depth tinting, Fresnel sky reflections, and dancing solar glints.
- **Curved Monaco Tunnel & Exit Bloom:** Dark curved tunnel ceiling lined with overhead emissive light strips streaking across the car's roof and hood, followed by a brief exposure/bloom burst when exiting into bright sunlight for the Nouvelle Chicane.
- **Riviera Street Canyon & Docked Yachts:** Stylized cream-and-terracotta buildings, palm trees, stone quay, and white yachts casting crisp high-noon shadows alongside subtle tarmac heat shimmer.

## Engine & Implementation Notes

- **Custom Water Material:** Implement a dedicated WESL `MaterialExtension` for the harbor plane with WebGL2/Metal compatibility.
- **Tunnel & Exit Flare:** Add procedural tunnel portal/ceiling geometry, interior point/strip lighting, and a camera distance/progress trigger for the exit bloom pulse.
- **Tight Street Width:** Tune barrier offsets and `BotDriver` cornering margins so AI laps remain clean through the Fairmont Hairpin and Nouvelle Chicane.

## Implementation Handoff

- Track layout & bot validation: [add-track](../../../../.agents/skills/add-track/SKILL.md)
- Atmosphere, sky dome, IBL & lighting wiring: [add-atmosphere](../../../../.agents/skills/add-atmosphere/SKILL.md)
