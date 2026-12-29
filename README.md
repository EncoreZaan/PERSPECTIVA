# PERSPECTIVA

Transforme une scène 3D en dessin de perspective exact à 1, 2 ou 3 points de fuite, avec sa vraie construction : ligne d'horizon, points de fuite, fuyantes, ligne de terre graduée, quadrillages, points de distance.

Tout est calculé, rien n'est décoratif : une fuyante passe par son point de fuite parce qu'elle est l'image d'une arête, pas parce qu'on l'a dessinée ainsi. Aucune IA générative n'intervient dans la géométrie.

100 % Rust. Un seul code pour le bureau (Windows, macOS, Linux) et le navigateur (iPad compris).

## Lancer

| Quoi | Commande |
| --- | --- |
| Application de bureau | `cargo run --release -p perspectiva-desktop` |
| La même, pilotable par une IA | `cargo run --release -p perspectiva-desktop -- --mcp` |
| Serveur MCP seul | `cargo build --release -p perspectiva-mcp` puis [docs/MCP.md](docs/MCP.md) |
| Web / iPad | dans `apps/perspectiva-web` : `trunk serve --release`, puis http://127.0.0.1:8080 |

Rust s'installe avec [rustup](https://rustup.rs) ; `rust-toolchain.toml` choisit la version et la cible WebAssembly. Le web demande en plus [Trunk](https://trunkrs.dev).

**Sur iPad** : ouvrir https://encorezaan.github.io/PERSPECTIVA/ dans Safari, puis Partager → Sur l'écran d'accueil. L'application s'ouvre ensuite sans réseau. Les projets restent sur l'appareil : rien n'est envoyé. Le site se met à jour à chaque envoi sur `main`, si toutes les vérifications passent.

## Ce qui marche aujourd'hui

- Pièce paramétrique, portes, fenêtres, sept formes de mobilier ; cube d'étude.
- Vues composées : frontale (pièce coupée ou observateur dedans), oblique (45° ou angle libre), plongeante.
- Hauteur d'œil de 1,00 à 1,90 m, champ de vision indépendant de l'orientation, décentrement, plan de coupe.
- Parties cachées exactes ; 13 calques réglables ; trois niveaux de construction.
- Export SVG, PDF, DXF et PNG à l'échelle du papier ; étapes cotées pour refaire le dessin à la main.
- Annuler/rétablir, sauvegarde automatique, fichier de projet versionné.
- 31 outils MCP pour Claude, Antigravity, OpenCode, Codex, Gemini CLI, Cursor, VS Code.

**Pas encore** : l'import de maquettes (GLB, OBJ, IFC, SketchUp). C'est la prochaine étape, voir [ROADMAP](docs/ROADMAP.md).

## Documentation

[Produit](docs/PRODUCT_SPEC.md) · [Architecture](docs/ARCHITECTURE.md) · [Géométrie](docs/GEOMETRY.md) · [Projection](docs/PROJECTION.md) · [MCP](docs/MCP.md) · [Format de fichier](docs/FILE_FORMAT.md) · [Import](docs/IMPORT_PIPELINE.md) · [Tests](docs/TEST_STRATEGY.md) · [Feuille de route](docs/ROADMAP.md) · Audits [BIMCraft](docs/integrations/BIMCRAFT_AUDIT.md) et [SketCraft](docs/integrations/SKETCRAFT_AUDIT.md) · [Règles pour les agents](AGENTS.md)
