# Architecture

```mermaid
graph TD
  geometry --> camera --> projection
  geometry --> scene
  projection --> visibility
  scene --> visibility --> construction --> export
  export --> project
  scene --> import --> project
  import --> platform
  scene --> project
  project --> mcp
  project --> ui
  renderer --> ui
  platform --> ui
  mcp --> desktop[apps/desktop]
  ui --> desktop
  ui --> web[apps/web]
```

| Caisse | Rôle | Ne fait pas |
| --- | --- | --- |
| `geometry` | Points, plans, coupes, conversions d'unités et d'axes | Connaître l'architecture ou l'écran |
| `camera` | Observateur, objectif, composition des vues | Projeter |
| `projection` | Projection, points de fuite, horizon | Dessiner |
| `scene` | Objets maillés, arêtes, sélection, coupes, plan, étages et pièces | Choisir un point de vue |
| `import` | GLB vers objets ; lancer BIMCraft pour ses projets | Projeter, choisir une vue |
| `visibility` | Parties cachées et rôle des arêtes | Choisir des couleurs |
| `construction` | Le `Drawing` : lignes et repères par calque | Mettre en page |
| `export` | Feuille, SVG, PDF, DXF, PNG | Recalculer la perspective |
| `project` | Document, session annulable, bilan, étapes à la main | Afficher |
| `mcp` | Outils pour les IA | Calculer quoi que ce soit |
| `renderer` | Triangles et lignes vers la carte graphique | Calculer de l'architecture |
| `platform` | Ouvrir, convertir et enregistrer, bureau et web | — |
| `ui` | Interface egui commune | Géométrie de la perspective |

## Une seule source de vérité

`Session` contient le document et son historique. La fenêtre et le serveur MCP partagent la même session (`SharedSession`) : ce qu'une IA change apparaît dans la fenêtre, et s'annule comme le reste. À chaque révision, le dessin est recalculé en entier à partir du document ; rien n'est retouché après coup.

## Décisions

- **egui 0.38 et wgpu 30** : egui-wgpu 0.38 est construit sur wgpu 30 ; prendre wgpu 31 ferait cohabiter deux versions.
- **glam en `f64`** pour l'algèbre : éprouvé, petit, sans dépendance. Le reste de la géométrie est ici.
- **WebGPU, sinon WebGL 2** dans le navigateur : les iPad sans WebGPU restent servis.
- **Le dessin 2D ne vient pas de la carte graphique.** Lire les arêtes dans une image donnerait une précision au pixel ; elles sont calculées, donc exportables en vectoriel.
- **MCP tôt** : demandé en cours de route, d'où `project`, `export` et `mcp` dès la première version.

- **BIMCraft hors du projet** : son moteur (590 000 lignes) prend 15 minutes à compiler. Le bureau appelle le programme installé ; le web charge un convertisseur compilé à part, dans `converters/`, qui a son propre espace de travail. Aucune caisse de l'application n'en dépend.

## Écarts avec la structure prévue

`perspectiva-core` n'existe pas : elle n'aurait rien contenu que `project` ne contienne. Mieux vaut pas de caisse qu'une caisse vide.
