# PERSPECTIVA

Transforme une maquette 3D en dessin de perspective exact à 1, 2 ou 3 points de fuite, avec toute sa construction : horizon, points de fuite, fuyantes, ligne de terre, points de distance et de mesure, œil rabattu, plan et rayons visuels, plans inclinés, cercles, ombres.

Tout est calculé, rien n'est décoratif : une fuyante passe par son point de fuite parce qu'elle est l'image d'une arête, pas parce qu'on l'a dessinée ainsi. Aucune IA générative n'intervient dans la géométrie.

100 % Rust. Un seul code pour le bureau (Windows, macOS, Linux) et le navigateur (iPad compris).

## Installer

- **Windows** : [télécharger PERSPECTIVA-installation.exe](https://github.com/EncoreZaan/PERSPECTIVA/releases/latest/download/PERSPECTIVA-installation.exe), l'ouvrir, cliquer « Installer ». Sans droits d'administrateur. Le programme n'est pas signé : Windows peut demander une confirmation (« Informations complémentaires », puis « Exécuter quand même »).
- **iPad**, au choix ([détail](docs/IPAD.md)) :
  - sans rien installer : ouvrir https://encorezaan.github.io/PERSPECTIVA/ dans Safari, puis Partager → Sur l'écran d'accueil. S'ouvre ensuite sans réseau.
  - l'application, plus rapide : [PERSPECTIVA-iPad.ipa](https://github.com/EncoreZaan/PERSPECTIVA/releases/latest/download/PERSPECTIVA-iPad.ipa), à signer avec son compte Apple.
- **Mac** (Apple et Intel) : [PERSPECTIVA-mac.zip](https://github.com/EncoreZaan/PERSPECTIVA/releases/latest/download/PERSPECTIVA-mac.zip). Elle n'est pas signée : au premier lancement, Réglages → Confidentialité et sécurité → « Ouvrir quand même ».
- **Linux** : [PERSPECTIVA-linux-x86_64.tar.gz](https://github.com/EncoreZaan/PERSPECTIVA/releases/latest/download/PERSPECTIVA-linux-x86_64.tar.gz), à décompresser.

Les projets restent sur l'appareil : rien n'est envoyé.

## En trois gestes

1. **Ouvrir** une maquette BIMCraft (`.bimc`, `.bimcraft`), IFC, Revit, SketchUp (`.skp`), SketchCraft, `.obj` ou `.glb` : bouton Ouvrir, menu « BIMCraft et SketchCraft », ou glisser le fichier dans la fenêtre. Étages, murs et pièces sont trouvés tout seuls, et la pièce principale est déjà dessinée.
2. **Placer une caméra** sur le plan, comme dans Revit : un clic pour l'œil, un clic pour ce qu'on regarde. Ou cliquer une pièce pour la cadrer entière, murs de devant coupés. Chaque caméra est une vue du projet.
3. **Régler** : de face, à 45° ou à 3 points ; hauteur de l'œil 1,20, 1,60, 2,00, 3,00 m ou au choix. Puis exporter.

Sur ordinateur, le dessin se refait tout seul chaque fois que la maquette est enregistrée dans BIMCraft ou SketchCraft, sans perdre les vues, les cotes ni les retouches. Avec le projet ouvert là-bas, menu « BIMCraft et SketchCraft » → **Ouvrir en direct** : même ce qui n'est pas enregistré se voit, chaque caméra devient une vue, et **Mettre ce dessin sur une feuille** l'y pose en vraies lignes. Le même menu ajoute des boutons PERSPECTIVA dans les deux logiciels ([détail](docs/LINKS.md)).

Dans le navigateur : `Projet → Mettre à jour la maquette`.

## Compiler

| Quoi | Commande |
| --- | --- |
| Application de bureau | `cargo run --release -p perspectiva-desktop` |
| La même, pilotable par une IA | `cargo run --release -p perspectiva-desktop -- --mcp` |
| Serveur MCP seul | `cargo build --release -p perspectiva-mcp` puis [docs/MCP.md](docs/MCP.md) |
| Web / iPad | dans `apps/perspectiva-web` : `trunk serve --release`, puis http://127.0.0.1:8080 |

Rust s'installe avec [rustup](https://rustup.rs) ; `rust-toolchain.toml` choisit la version et la cible WebAssembly. Le web demande en plus [Trunk](https://trunkrs.dev).

Le site se met à jour à chaque envoi sur `main`, si toutes les vérifications passent. `sh apps/perspectiva-setup/publier.sh --envoyer` fabrique le programme Windows sur l'ordinateur et le publie, GitHub ajoute Mac, Linux et iPad ; les nouveautés sont dans `docs/versions`.

## Ce qui marche aujourd'hui

- Maquettes BIMCraft, IFC, Revit, SketchUp, SketchCraft, OBJ et GLB : unités, axes, étages, pièces et catégories reconnus ; sur neuf maquettes réelles (jusqu'à 122 000 triangles), ouverture en moins d'une demi-seconde et dessin en 0,2 s au plus sur un PC.
- Caméras sur le plan, plusieurs vues par projet, murs de devant coupés.
- Pièce paramétrique, portes, fenêtres, sept formes de mobilier ; cube d'étude.
- Vues composées : frontale (pièce coupée ou observateur dedans), oblique (45° ou angle libre), plongeante.
- Hauteur d'œil libre, champ de vision indépendant de l'orientation, décentrement. Coupes placées sur le plan ou à une hauteur : perspective coupée, murs pleins.
- Parties cachées exactes. 42 calques, réglables un par un ou par groupe : visibilité, opacité, couleur, épaisseur, tirets ; opacité de toute la construction, et palette « crayon noir ». Un trait touché sur le dessin se règle sur place.
- Ombres propres et portées, au soleil ou à la lampe, avec leurs rayons.
- Points de fuite des toits, rampes et escaliers ; cercles en perspective.
- Cotes, textes, crayon, ligne, cercle et gomme par-dessus le dessin.
- Aux doigts et à l'Apple Pencil, en portrait et en paysage : paume ignorée, trait qui suit la pression, deux doigts pour déplacer ou annuler.
- Export SVG, PDF, DXF et PNG à l'échelle du papier, d'une vue ou de toutes ; étapes cotées pour refaire le dessin à la main.
- « Tous les traits » : toute la construction d'un coup, comme sur une planche faite à la main, avec le croquis de plan coté dans le coin et la méthode des carrés et diagonales ; opacité du général au détail.
- Plan de construction posé sur le dessin ou non ; construction refaite pas à pas à l'écran, étape par étape et objet par objet, ou en planches PDF ; exercices avec corrigé ; points de vue proposés.
- Annuler/rétablir, sauvegarde automatique, fichier de projet versionné (`.perspectiva`, maquette comprise).
- Montré en direct sur un iPad du même Wi-Fi ([détail](docs/IPAD.md)).
- 66 outils MCP pour Claude, Antigravity, OpenCode, Codex, Gemini CLI, Cursor, VS Code.

**Limites** : sur ordinateur, IFC et Revit demandent BIMCraft installé ; les meubles d'un fichier Revit deviennent des boîtes, l'IFC les garde ; un navigateur refuse un Revit de plus de 100 Mo. Suite dans la [feuille de route](docs/ROADMAP.md).

## Documentation

[Produit](docs/PRODUCT_SPEC.md) · [Architecture](docs/ARCHITECTURE.md) · [Géométrie](docs/GEOMETRY.md) · [Projection](docs/PROJECTION.md) · [Construction](docs/CONSTRUCTION.md) · [MCP](docs/MCP.md) · [Format de fichier](docs/FILE_FORMAT.md) · [Import](docs/IMPORT_PIPELINE.md) · [BIMCraft et SketchCraft](docs/LINKS.md) · [iPad](docs/IPAD.md) · [Tests](docs/TEST_STRATEGY.md) · [Feuille de route](docs/ROADMAP.md) · Audits [BIMCraft](docs/integrations/BIMCRAFT_AUDIT.md) et [SketCraft](docs/integrations/SKETCRAFT_AUDIT.md) · [Avancement](docs/AVANCEMENT.md) · [Règles pour les agents](AGENTS.md)
