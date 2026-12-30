# Architecture

```mermaid
graph TD
  geometry --> camera --> projection
  geometry --> scene
  projection --> visibility
  scene --> visibility --> construction --> export
  export --> project
  scene --> import --> project
  programs --> project
  project --> platform
  scene --> project
  project --> mcp
  project --> share
  share --> ui
  share --> mcp
  project --> ui
  renderer --> ui
  platform --> ui
  mcp --> desktop[apps/desktop]
  ui --> desktop
  ui --> web[apps/web]
  desktop --> setup[apps/setup]
  mcp --> setup
```

| Caisse | Rôle | Ne fait pas |
| --- | --- | --- |
| `geometry` | Points, plans, coupes, conversions d'unités et d'axes ; répartir un calcul sur les cœurs | Connaître l'architecture ou l'écran |
| `camera` | Observateur, objectif, composition des vues | Projeter |
| `projection` | Projection, points de fuite, horizon | Dessiner |
| `scene` | Objets maillés, arêtes, sélection, coupes, plan, étages et pièces | Choisir un point de vue |
| `import` | SketchUp, OBJ, SketchCraft et GLB vers objets, caméras des projets ; lancer BIMCraft pour les siens | Projeter, choisir une vue |
| `visibility` | Parties cachées, vues de l'œil ou de la lumière, et rôle des arêtes | Choisir des couleurs |
| `construction` | Le `Drawing` : lignes et repères par calque, ombres, cotes, retouches ([détail](CONSTRUCTION.md)) | Mettre en page |
| `export` | Feuille, SVG, PDF, DXF, PNG | Recalculer la perspective |
| `programs` | Parler aux fenêtres de BIMCraft et SketchCraft, y poser dessins et caméras, installer leurs boutons et attendre leurs demandes ([détail](LINKS.md)) | Calculer un dessin |
| `project` | Document, session annulable, bilan, étapes à la main, suivi de la maquette, caméras devenues vues | Afficher |
| `share` | Montrer le projet sur un iPad du même Wi-Fi ([détail](IPAD.md)) | Recevoir quoi que ce soit de lui |
| `mcp` | Outils pour les IA | Calculer quoi que ce soit |
| `renderer` | Triangles de la vue 3D et traits du dessin vers la carte graphique | Calculer de l'architecture |
| `platform` | Ouvrir, convertir et enregistrer, bureau, web et iPad | — |
| `ui` | Interface egui commune ; doigts et stylet ([détail](IPAD.md)) | Géométrie de la perspective |
| `setup` | Programme d'installation Windows : lui-même suivi d'une archive | Demander des droits d'administrateur |

## Une seule source de vérité

`Session` contient le document et son historique. La fenêtre et le serveur MCP partagent la même session (`SharedSession`) : ce qu'une IA change apparaît dans la fenêtre, et s'annule comme le reste. À chaque révision, le dessin est recalculé en entier à partir du document ; les retouches à la main sont des données du document, appliquées en dernier.

## Vitesse

Trois règles, dans cet ordre :

1. **Le calcul se partage entre tous les cœurs** par `spread`, `gather` et `both` (`geometry/src/spread.rs`, sur `rayon`). Les résultats reviennent toujours dans l'ordre des entrées : le dessin est le même au bit près sur un cœur ou sur vingt. Rien n'est partagé dans un navigateur, qui n'offre qu'un cœur sans réglage particulier du serveur.
2. **La fenêtre n'attend pas** (`ui/src/aside.rs`). Elle laisse 10 ms au dessin pour arriver, puis garde l'ancien et prend le nouveau quand il est là. Pendant une rotation, un seul dessin se calcule à la fois ; le suivant part de l'état le plus récent. Au-delà de 250 ms, une roue le signale. Pas à pas, exports et recherche de points de vue se font aussi à côté.
3. **Les traits sont gardés par la carte graphique** (`renderer/src/lines.rs`, `ui/src/strokes.rs`). Elle place chaque trait, son épaisseur et ses tirets ; déplacer la feuille ne lui envoie que la vue. Les traits sont coupés en `f64` à une zone trois fois plus large que la vue, puis donnés en `f32` depuis son milieu ; ils sont renvoyés quand la vue en sort, ou qu'elle devient 64 fois plus petite. Les textes, les croix et les retouches restent à egui, entre les calques. Sans carte graphique, les traits sont faits un par un, comme avant.

## Décisions

- **egui 0.38 et wgpu 30** : egui-wgpu 0.38 est construit sur wgpu 30 ; prendre wgpu 31 ferait cohabiter deux versions.
- **glam en `f64`** pour l'algèbre : éprouvé, petit, sans dépendance. Le reste de la géométrie est ici.
- **WebGPU, sinon WebGL 2** dans le navigateur : les iPad sans WebGPU restent servis.
- **Le dessin 2D ne vient pas de la carte graphique.** Lire les arêtes dans une image donnerait une précision au pixel ; elles sont calculées, donc exportables en vectoriel.
- **MCP tôt** : demandé en cours de route, d'où `project`, `export` et `mcp` dès la première version.

- **BIMCraft hors du projet** : son moteur (590 000 lignes) prend 15 minutes à compiler. Le bureau appelle le programme installé ; le web charge un convertisseur compilé à part, dans `converters/`, qui a son propre espace de travail. Aucune caisse de l'application n'en dépend. L'application iPad, qui ne peut appeler aucun programme, le contient : `apps/perspectiva-ipad` a donc aussi son propre espace de travail, ses licences et ses vérifications.

- **Des extensions, pas de copie modifiée** de BIMCraft ni de SketchCraft : elles passent par ce que ces logiciels offrent à tous, et survivent à leurs mises à jour. Voir [LINKS](LINKS.md).

## Écarts avec la structure prévue

`perspectiva-core` n'existe pas : elle n'aurait rien contenu que `project` ne contienne. Mieux vaut pas de caisse qu'une caisse vide.
