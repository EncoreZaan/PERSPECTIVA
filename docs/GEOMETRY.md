# Géométrie

## Conventions

- Mètres, `f64`, repère direct : x est, y nord, z haut. Pour une pièce faite ici, l'origine est son coin sud-ouest, au sol fini ; une maquette importée garde la sienne.
- Murs numérotés 0 est, 1 nord, 2 ouest, 3 sud, comptés depuis la direction des murs du bâtiment. Les angles tournent dans le sens inverse des aiguilles d'une montre, depuis l'est.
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

Il n'y a ni pixels ni échantillonnage. Un index range les triangles par endroit de l'image : une arête n'est comparée qu'à ceux qui peuvent la couvrir. Il ne change aucun résultat, seulement le temps. Mesures : `cargo run --release -p perspectiva-project --example measure -- <dossier d'images> <maquettes.glb>`.

## Objets qui se traversent

Une poutre qui entre dans un mur ne partage aucune arête avec lui : la ligne où ils se rencontrent est calculée à part, module `seams`.

1. Chaque paire de triangles de deux objets différents dont les boîtes se touchent est comparée. La droite commune à leurs plans est bornée par les deux triangles ; la partie commune est un morceau de la ligne.
2. Il faut une vraie traversée, plus profonde que 0,1 mm des deux côtés. Deux objets seulement posés l'un contre l'autre ne donnent rien : leurs propres arêtes suffisent.
3. Les morceaux alignés sont réunis, ceux qui longent une arête déjà dessinée sont retirés.

Ces lignes passent ensuite par les parties cachées comme toute autre arête. Vérifié sur 200 paires de boîtes au hasard, contre un calcul par demi-espaces qui ne connaît pas les triangles.

## Reconnaître un bâtiment

Dans `perspectiva-scene`, module `survey`, à partir des triangles seuls :

- **Direction des murs** : médiane, pondérée par les surfaces, des directions des faces verticales ramenées à un quart de tour. Une médiane, pas une moyenne : quelques biais ne la déplacent pas.
- **Étages** : hauteurs des faces de sol tournées vers le haut, à surface notable ; la chape posée sur sa dalle compte pour un seul sol.
- **Pièce autour d'un point** : neuf rayons dans chacune des quatre directions des murs, à trois hauteurs. La distance qui met d'accord le plus de rayons l'emporte, et le nu d'un mur prime sur le vitrage qui est en retrait. Le plafond est la hauteur la plus fréquente sur vingt-cinq points. Une pièce non rectangulaire donne la boîte des murs vus depuis ce point.
- **Liste des pièces** : la même recherche des deux côtés de chaque mur et sur une trame, les plus vastes d'abord ; couloirs, pièces en partie masquées et pièces sans sol modelé passent après.

Quand l'œil est hors de la pièce, `Scene::cut` coupe les maillages par les plans des murs tournés vers lui, à leur nu intérieur. Les triangles sont vraiment coupés : le trait de coupe est leur intersection avec le plan.

Les coupes libres sont les mêmes plans, placés par la personne (`Section`) : debout, le long d'une ligne du plan, ou de niveau, à une hauteur.

Une maquette n'a que des surfaces : coupé, un mur serait ouvert et montrerait son intérieur. `Scene::caps` le bouche. Le contour laissé sur le plan est découpé en bandes entre les hauteurs de ses extrémités ; dans une bande, on est tour à tour dehors et dedans d'un segment au suivant. Une bande au nombre impair de segments est celle d'une surface qui n'enferme rien : elle reste ouverte. Les morceaux séparés d'un objet sont remplis chacun de leur côté. Ces faces cachent ce qui est derrière et ne tracent rien. Essai : 60 coupes au hasard comparées à des rayons lancés dans les solides.
