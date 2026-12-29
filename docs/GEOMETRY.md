# Géométrie

## Conventions

- Mètres, `f64`, repère direct : x est, y nord, z haut. L'origine est le coin sud-ouest de la pièce, au sol fini.
- Murs numérotés 0 est, 1 nord, 2 ouest, 3 sud. Les angles tournent dans le sens inverse des aiguilles d'une montre, depuis l'est.
- `source_to_world(UpAxis, LengthUnit)` est le seul endroit où une source étrangère (millimètres, Y vers le haut…) change de repère.

## Tolérances

| Constante | Valeur | Sert à |
| --- | --- | --- |
| `LENGTH_TOLERANCE` | 10⁻⁵ m | dire que deux points sont le même |
| `ANGLE_TOLERANCE` | 10⁻⁹ | dire que des directions sont parallèles |
| `SIDE_SLACK` | 10⁻⁷ | éviter qu'une face cache ses propres bords |

## Maillages et arêtes

Les sommets confondus sont soudés, puis chaque arête garde les faces qui la touchent. Une arête est dessinée si elle borde le maillage, si ses faces font un angle de plus de 20°, ou si elle forme la silhouette vue de l'œil. C'est ce qui évite les diagonales de triangulation et les génératrices des cylindres.

## Parties cachées

Méthode analytique, dans `perspectiva-visibility` :

1. L'œil et un triangle forment une pyramide ; ce qui est dans la pyramide et derrière le plan du triangle est caché.
2. Un segment y entre et en sort au plus une fois, car la région est convexe : on obtient l'intervalle caché en coupant le segment par quatre demi-espaces.
3. Les intervalles de tous les triangles sont réunis ; leur complément est visible.

Il n'y a ni pixels ni échantillonnage. Le coût est arêtes × triangles, réduit en écartant d'abord les triangles trop loin ou ailleurs dans l'image. C'est immédiat pour une pièce meublée ; les grandes maquettes importées demanderont un index spatial (voir [ROADMAP](ROADMAP.md)).
