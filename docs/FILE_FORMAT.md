# Format de projet

| Fichier | Quand |
| --- | --- |
| `nom.perspectiva` | tout projet. Archive ZIP : `project.json` et, si une maquette a été importée, `maquette.glb` |
| `nom.perspectiva.json` | le `project.json` seul, lisible et comparable ligne à ligne. Refusé quand le projet contient une maquette |

Exemples dans [`fixtures/`](../fixtures).

| Champ | Contenu |
| --- | --- |
| `schema` | version du format, actuellement 6 |
| `name` | nom du projet |
| `model` | pièce ou volume fait dans PERSPECTIVA : volume, ouvertures, objets, en mètres |
| `imported` | vrai si le modèle est `maquette.glb` ; `model` ne sert alors pas |
| `adjustment` | correction de la maquette : `scale` (mètres par unité du fichier), `quarters` (quarts de tour autour de x) |
| `observer` | la vue dessinée, voir ci-dessous |
| `views`, `view` | les vues gardées (`id`, `name`, `observer`, et `camera` quand la vue vient d'une caméra de BIMCraft ou SketchCraft) et l'identifiant de celle qui est dessinée |
| `left_out` | caméras dont la vue a été supprimée ici, pour qu'elles ne reviennent pas |
| `hidden` | identifiants des objets masqués |
| `grid`, `level`, `layers` | maille, niveau et calques forcés |
| `styles`, `palette` | couleur, épaisseur, opacité et tirets des calques changés ; palette des autres |
| `strength`, `strengths` | opacité de toute la construction, de 0 à 2 ; celle de chaque groupe changé, de 0 à 1 |
| `plan`, `sketch`, `side` | plan au-dessus du dessin ou non ; croquis de plan dans le coin ou non ; côté des carrés en mètres, absent s'il est choisi seul |
| `light` | lumière des ombres : soleil ou lampe, écart des hachures ; absente sans ombres |
| `circles`, `dimensions` | cercles et cotes, en mètres dans l'espace |
| `notes`, `retouches` | textes et traits à la main, en millimètres d'image depuis le point principal ; `widths`, l'épaisseur en chaque point d'un trait fait au stylet, absente si elle ne change pas |
| `sheet` | papier, marge, cadrage |

Un observateur : position `x`, `y`, sol `floor`, hauteur `eye_height` au-dessus de ce sol, direction et inclinaison en degrés, champ, cadre, décentrement en mm, `cut`, point visé `target`, `open_room` (couper les murs devant la pièce), `framed` (recadrer quand un réglage change).

Le dessin n'est pas enregistré : il se recalcule à l'identique. Le GLB est celui de l'import, à l'octet près ; une maquette SketchUp, OBJ ou SketchCraft y est gardée une fois traduite.

`circles`, `dimensions`, `notes` et `retouches` ont un champ `view` : l'identifiant de leur vue, ou vide pour toutes.

Le projet ne dit pas d'où vient la maquette, pour ne pas donner les dossiers de l'ordinateur à qui le reçoit. Ce lien est gardé à part, sur l'ordinateur.

## Règles

- Un `schema` plus récent que le logiciel est refusé avec un message clair, jamais lu à moitié.
- Tout est contrôlé à l'ouverture : nombres finis, limites, identifiants uniques, taille de l'archive.
- Un nombre relu est exactement celui qui a été écrit.
- Les tests relisent les fichiers de `fixtures/` : un changement de format involontaire les fait échouer.

## Versions

- **1** : une seule vue, pas de maquette. Toujours lue ; sa vue devient « Vue 1 » et garde son dessin. Exemples dans `fixtures/format-1`.
- **2** : vues multiples, maquette importée, archive `.perspectiva`, sol de l'observateur. Toujours lue. Exemples dans `fixtures/format-2`.
- **3** : opacité et palette, lumière, cercles, cotes, textes, retouches, correction de la maquette. Un projet plus ancien s'ouvre sans rien de tout cela, avec les mêmes traits. Toujours lue. Exemple dans `fixtures/format-3`.
- **4** : caméras des vues venues de BIMCraft et SketchCraft. Un projet plus ancien s'ouvre à l'identique, ses vues ne sont liées à aucune caméra. Toujours lue. Exemple dans `fixtures/format-4`.
- **5** : `sections`, les coupes libres de chaque vue (un point du plan et la direction gardée), et `constructed`, les objets dont on montre la construction (absent : tous), `plan`, le plan de construction posé sur le dessin ou non, et `widths`, l'épaisseur d'un trait en chaque point. Un projet plus ancien s'ouvre sans coupe, tous ses objets construits, et sans le plan, sauf si on l'avait demandé pour lui-même. Toujours lue. Exemple dans `fixtures/format-5`.
- **6** : `sketch`, `side` et `strengths`, et une opacité de construction qui peut monter à 2. Un projet plus ancien s'ouvre sans le croquis, avec l'opacité qu'il avait ; le niveau « Complet » y montre en plus les carrés et leurs diagonales. Exemple dans `fixtures/format-6`.
