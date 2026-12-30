# Format de projet

| Fichier | Quand |
| --- | --- |
| `nom.perspectiva` | tout projet. Archive ZIP : `project.json` et, si une maquette a été importée, `maquette.glb` |
| `nom.perspectiva.json` | le `project.json` seul, lisible et comparable ligne à ligne. Refusé quand le projet contient une maquette |

Exemples dans [`fixtures/`](../fixtures).

| Champ | Contenu |
| --- | --- |
| `schema` | version du format, actuellement 2 |
| `name` | nom du projet |
| `model` | pièce ou volume fait dans PERSPECTIVA : volume, ouvertures, objets, en mètres |
| `imported` | vrai si le modèle est `maquette.glb` ; `model` ne sert alors pas |
| `observer` | la vue dessinée, voir ci-dessous |
| `views`, `view` | les vues gardées (`id`, `name`, `observer`) et l'identifiant de celle qui est dessinée |
| `hidden` | identifiants des objets masqués |
| `grid`, `level`, `layers`, `styles` | construction et traits |
| `sheet` | papier, marge, cadrage |

Un observateur : position `x`, `y`, sol `floor`, hauteur `eye_height` au-dessus de ce sol, direction et inclinaison en degrés, champ, cadre, décentrement en mm, `cut`, point visé `target`, `open_room` (couper les murs devant la pièce), `framed` (recadrer quand un réglage change).

Le dessin n'est pas enregistré : il se recalcule à l'identique. Le GLB est celui de l'import, à l'octet près.

## Règles

- Un `schema` plus récent que le logiciel est refusé avec un message clair, jamais lu à moitié.
- Tout est contrôlé à l'ouverture : nombres finis, limites, identifiants uniques, taille de l'archive.
- Un nombre relu est exactement celui qui a été écrit.
- Les tests relisent les fichiers de `fixtures/` : un changement de format involontaire les fait échouer.

## Versions

- **1** : une seule vue, pas de maquette. Toujours lue ; sa vue devient « Vue 1 » et garde son dessin. Exemples dans `fixtures/format-1`.
- **2** : vues multiples, maquette importée, archive `.perspectiva`, sol de l'observateur.
