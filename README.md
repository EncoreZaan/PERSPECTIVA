# PERSPECTIVA

Transforme une maquette 3D en dessin de perspective exact à 1, 2 ou 3 points de fuite, avec sa vraie construction : ligne d'horizon, points de fuite, fuyantes, ligne de terre graduée, quadrillages, points de distance.

Tout est calculé, rien n'est décoratif : une fuyante passe par son point de fuite parce qu'elle est l'image d'une arête, pas parce qu'on l'a dessinée ainsi. Aucune IA générative n'intervient dans la géométrie.

100 % Rust. Un seul code pour le bureau (Windows, macOS, Linux) et le navigateur (iPad compris).

## En trois gestes

1. **Ouvrir** la maquette BIMCraft (`.bimc`, `.bimcraft`) ou un `.glb` : bouton Ouvrir, ou glisser le fichier dans la fenêtre. Étages, murs et pièces sont trouvés tout seuls, et la pièce principale est déjà dessinée.
2. **Placer une caméra** sur le plan, comme dans Revit : un clic pour l'œil, un clic pour ce qu'on regarde. Ou cliquer une pièce pour la cadrer entière, murs de devant coupés. Chaque caméra est une vue du projet.
3. **Régler** : de face, à 45° ou à 3 points ; hauteur de l'œil 1,20, 1,60, 2,00, 3,00 m ou au choix. Puis exporter.

Quand la maquette change, `Projet → Mettre à jour la maquette` la remplace en gardant les vues.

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

- Maquettes BIMCraft et GLB : unités, axes, étages, pièces et catégories reconnus ; sur neuf maquettes réelles (jusqu'à 122 000 triangles), ouverture en moins d'une demi-seconde et dessin en 0,2 s au plus sur un PC.
- Caméras sur le plan, plusieurs vues par projet, murs de devant coupés.
- Pièce paramétrique, portes, fenêtres, sept formes de mobilier ; cube d'étude.
- Vues composées : frontale (pièce coupée ou observateur dedans), oblique (45° ou angle libre), plongeante.
- Hauteur d'œil libre, champ de vision indépendant de l'orientation, décentrement, plan de coupe.
- Parties cachées exactes ; 13 calques réglables ; trois niveaux de construction.
- Export SVG, PDF, DXF et PNG à l'échelle du papier ; étapes cotées pour refaire le dessin à la main.
- Annuler/rétablir, sauvegarde automatique, fichier de projet versionné (`.perspectiva`, maquette comprise).
- 41 outils MCP pour Claude, Antigravity, OpenCode, Codex, Gemini CLI, Cursor, VS Code.

**Pas encore** : OBJ et SketchUp ; IFC et Revit passent par BIMCraft, sur ordinateur. Voir [ROADMAP](docs/ROADMAP.md).

## Documentation

[Produit](docs/PRODUCT_SPEC.md) · [Architecture](docs/ARCHITECTURE.md) · [Géométrie](docs/GEOMETRY.md) · [Projection](docs/PROJECTION.md) · [MCP](docs/MCP.md) · [Format de fichier](docs/FILE_FORMAT.md) · [Import](docs/IMPORT_PIPELINE.md) · [Tests](docs/TEST_STRATEGY.md) · [Feuille de route](docs/ROADMAP.md) · Audits [BIMCraft](docs/integrations/BIMCRAFT_AUDIT.md) et [SketCraft](docs/integrations/SKETCRAFT_AUDIT.md) · [Règles pour les agents](AGENTS.md)
