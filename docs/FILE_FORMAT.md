# Format de projet

Aujourd'hui : un fichier `nom.perspectiva.json`, lisible et comparable ligne à ligne. Exemples dans [`fixtures/`](../fixtures).

| Champ | Contenu |
| --- | --- |
| `schema` | version du format, actuellement 1 |
| `name` | nom du projet |
| `model` | volume, ouvertures, objets, en mètres |
| `observer` | position, hauteur d'œil, direction, inclinaison (degrés), champ, cadre, décentrement (mm), coupe |
| `hidden` | identifiants des objets masqués |
| `grid`, `level`, `layers`, `styles` | construction et traits |
| `sheet` | papier, marge, cadrage |

Le dessin n'est pas enregistré : il se recalcule à l'identique.

## Règles

- Un `schema` plus récent que le logiciel est refusé avec un message clair, jamais lu à moitié.
- Tout est contrôlé à l'ouverture : nombres finis, limites, identifiants uniques.
- Un nombre relu est exactement celui qui a été écrit.
- Les tests relisent les fichiers de `fixtures/` : un changement de format involontaire les fait échouer.

## Prévu

Quand les maquettes importées et leurs textures devront voyager avec le projet, le fichier deviendra une archive `.perspectiva` (ZIP) : ce même JSON, le maillage normalisé et le fichier source. Les `.perspectiva.json` resteront lisibles.
