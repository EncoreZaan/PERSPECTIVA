# Construction

Comment chaque trait est calculé. Le code est dans `perspectiva-construction` ; le vocabulaire de la projection est dans [PROJECTION](PROJECTION.md).

Règle : un trait est l'image d'une droite de l'espace, ou une figure dont la propriété est démontrée ci-dessous. Quand un point n'existe pas (parallèles au tableau, regard incliné), le trait n'est pas tracé.

## Les 42 calques

Chaque calque s'affiche ou non, avec sa couleur, son épaisseur, son opacité et ses tirets. L'opacité se règle à trois endroits, qui se multiplient : toute la construction (calques ●, de 0 à 200 %), un groupe, un calque ; un trait n'est jamais plus fort que plein. « Tous les traits » montre tout à la fois et, touché de nouveau, rend les réglages d'avant. La palette « Crayon noir » met tout en noir : seules l'opacité et l'épaisseur distinguent alors les traits.

| Groupe | Calques |
| --- | --- |
| Le dessin | contours principaux, contours secondaires, coupe, arêtes cachées, cercles tracés |
| Ombres | ombre propre, ombre portée, contours des ombres, rayons lumineux |
| ● Repères | horizon (LH), points de fuite (PF), ligne de terre (LT), point principal (P), repères verticaux, axes, cercle de vision |
| ● Fuyantes | du volume, plans inclinés |
| ● Construction des objets | boîtes, empreintes au sol, hauteurs reportées, mise en place au sol, diagonales des boîtes, fuyantes des objets |
| ● Mesures et quadrillages | sol, murs, plafond, points de distance (D), points de mesure (M), échelle des hauteurs |
| ● Construction depuis le plan | œil rabattu, plan au-dessus, rayons visuels, croquis de plan, ses carrés et diagonales |
| ● Carrés, cercles et diagonales | carrés, leurs diagonales, diagonales et milieux, cercles en perspective |
| Cotes, textes et retouches | cotes, textes, retouches |

Le niveau (simplifié, intermédiaire, complet) choisit d'un coup ce qui se voit ; un calque réglé à la main garde son réglage. « Complet » montre tout, sauf le plan et le croquis de plan, qui se choisissent à part ; les ombres demandent en plus une lumière.

## L'œil rabattu

Tourné autour de l'horizon jusque dans le tableau, l'œil tombe à `√(d² + f²)` de LH, où `d` est l'écart du point principal à LH. De là, toute direction horizontale se voit sous son angle vrai. Les droites vers PF1 et PF2 y font donc un angle droit, et l'œil est sur le demi-cercle de diamètre PF1–PF2 (Thalès).

## Points de mesure

Pour reporter une longueur sur une fuyante partant du tableau en A : on la porte sur LT à partir de A, puis on la conduit vers M. Les deux longueurs égales et la droite qui les joint font un triangle isocèle ; M est le point de fuite de cette droite. On le trouve aussi au compas : M est sur LH, à la distance PF–œil rabattu. Les deux façons sont comparées dans les tests.

Les points de distance D1 et D2 sont le même procédé pour les diagonales à 45° des murs. De face ce sont 45G et 45D, à 45° le point PF : ils ne portent alors que ce nom.

## Plan au-dessus et rayons visuels

Le plan est posé au-dessus du dessin à l'échelle `f / distance du tableau`. Chaque rayon visuel coupe alors la trace du tableau exactement à la verticale du point qu'il montre : il suffit de descendre. Les parallèles aux murs menées de l'œil coupent la trace au-dessus des points de fuite.

Quand le regard est penché, le tableau l'est aussi : sa trace est prise là où il coupe la hauteur de l'œil, c'est-à-dire sur l'horizon. On descend donc de la trace jusqu'à LH, puis on mène à PF3, où fuient les verticales : l'angle est sur cette ligne.

**« Plan de construction sur le dessin »** : oui ou non, quel que soit le niveau, pour toutes les vues (`plan` dans le projet). Avec lui, la feuille montre le cadre et le plan entier au-dessus ; le reste de la construction s'arrête au cadre, comme sans lui.

## Croquis de plan

Dans le coin de la feuille, à l'échelle, ce que l'on pose avant de commencer (`sketch.rs`) : le plan tourné pour que le regard monte, découpé en carrés avec leurs diagonales, l'observateur et sa flèche, les longueurs des côtés, les objets nommés avec leur hauteur, HSP (la hauteur sous plafond) ou H, et à côté le mur d'en face, ou la façade, avec ses hauteurs en centimètres et LH. Les autres traits s'arrêtent à son bord.

Un observateur trop loin est ramené au bord, et sa vraie distance est écrite (« O à 5,8 m »). Sept objets au plus sont nommés, les plus grands ; vu de dehors, seulement ceux que l'on voit. Case « Croquis de plan dans le coin », dans un projet neuf cochée, dans un ancien non.

## Carrés et diagonales

La méthode la plus courante à la main (`squares.rs`). Le sol, les murs et le plafond sont découpés en vrais carrés. Leurs diagonales sont les droites à 45° de la pièce : là où elles coupent les fuyantes se trouve chaque rangée. Une seule largeur suffit donc à trouver toutes les profondeurs.

Trois points de l'horizon servent à tout, à une longueur focale l'un de l'autre :

| Vue | PF au centre | 45G à gauche, 45D à droite |
| --- | --- | --- |
| De face | les murs (PF1) | les diagonales des carrés |
| À 45° | les diagonales des carrés (PF) ; l'autre sens est horizontal | les murs : ce sont PF1 et PF2 |
| Autre angle | rien | rien : les murs vont à PF1 et PF2, les diagonales à D1 et D2 |

Ils font partie des points de fuite, donc se voient à tous les niveaux. Quand la feuille est trop étroite pour eux, une flèche au bout de l'horizon donne leur nom et leur distance au cadre, en millimètres de papier.

Le côté est choisi pour qu'il y ait peu de carrés et qu'ils tombent juste (1 m pour une pièce de 5 × 4 m), ou donné par « Côté des carrés ». S'ils ne tombent pas juste, la dernière rangée est coupée par le mur.

L'horizon et la ligne de terre dépassent tous les points qu'ils portent. Un point de fuite plus loin que deux largeurs d'image garde ses fuyantes, qui s'arrêtent alors au bord du dessin.

## Construction des objets

Chaque meuble, porte, fenêtre ou autre objet du dessin est construit comme on le ferait à la règle, même ses parties cachées. Dans l'ordre :

1. **Mise en place au sol** : la distance de chaque angle à l'arête du tableau est portée sur LT, conduite vers M1 ou M2 jusqu'au bord du sol, puis les parallèles aux murs se croisent à l'angle cherché.
2. **Empreinte au sol** : le plan de l'objet, toutes arêtes comprises, posé au sol, et les verticales qui en montent.
3. **Hauteurs reportées** : chaque hauteur est lue sur l'arête du tableau, où elle est vraie, puis conduite à l'objet le long des murs, vers les points de fuite.
4. **Boîte** : la plus petite boîte droite qui contient l'objet, tournée comme lui (`Object::enclosing`). Ses **diagonales** donnent les milieux de ses faces.
5. **Fuyantes** : chaque arête, vue ou cachée, prolongée jusqu'à son point de fuite. Un objet tourné autrement que les murs a les siens, nommés F1, F2…

Deux arêtes sur une même droite n'en donnent qu'une. Les murs, sols, plafonds et toits, d'où l'on mesure, n'ont que leurs fuyantes. Un objet entièrement caché hors de la pièce n'est pas construit. Au-delà de 24 hauteurs pour un objet, celles des plus longues arêtes sont gardées ; les arêtes de moins de 5 cm qui ne suivent pas les côtés de l'objet sont les facettes d'une forme ronde, que ses cercles construisent.

Les essais refont cette construction sur le papier seul, avec des intersections de droites, et retombent sur la projection de l'objet.

« Construire cet objet seul » laisse la construction d'un seul objet.

## Étapes et planches

Le dessin terminé est repris dans l'ordre où on le ferait à la main (`Stages`) : le croquis de plan, l'œil et l'horizon, le plan et les rayons, les points de fuite, la ligne de terre et les hauteurs vraies, les points de mesure, la pièce ou le volume, les quadrillages, les carrés et leurs diagonales, puis chaque objet en trois étapes (sa place au sol, sa hauteur et sa boîte, ses arêtes), les pentes, les cercles, les ombres et la mise au net. Chaque trait du dessin est dans une étape, et aucune étape n'en a d'autres : un essai le vérifie. Les textes donnent les vraies longueurs à porter. Au-delà de 60 objets, les plus petits sont dessinés ensemble.

- **À l'écran**, « Pas à pas » trace les étapes l'une après l'autre ; flèches du clavier ou « Lecture ».
- **Sur papier**, « Planches de construction (PDF) », pour une vue ou pour toutes : toute la construction sur une page, puis le plan et la vue de côté avec l'observateur, le tableau et les rayons, puis les étapes par quatre.

Sur le plan et la vue de côté (`setup_plan`, `setup_profile`), les endroits où les rayons coupent le tableau, mesurés à la règle, redonnent le dessin : c'est ce que vérifient les essais, à un, deux et trois points de fuite.

## Exercices

« Exporter », « Exercice avec corrigé (PDF) » : l'énoncé sur une page, la réponse sur l'autre à la même échelle, pour les superposer. Trois sujets : retrouver l'horizon et les points de fuite ; mesurer la pièce avec les points de mesure (vue horizontale à deux points de fuite) ; mettre un objet en place dans la pièce donnée sans lui. Une vue qui ne s'y prête pas est refusée : points de fuite à plus de cinq largeurs de cadre, regard penché pour les mesures.

## Plans inclinés

Toits, rampes et escaliers sont trouvés dans la maquette : faces ni horizontales ni verticales, et nez de marches alignés. Pour chaque pente :

- son point de fuite est celui de sa ligne de plus grande pente : aérien (PFA) si elle monte en s'éloignant, terrestre (PFT) si elle descend ;
- il est à l'aplomb du point de fuite de la même direction prise à l'horizontale ;
- la ligne de fuite du plan porte tous les points de fuite de ses droites.

Les douze plus grandes sont tracées ; au-delà le dessin ne se lit plus.

## Cercles

L'image d'un cercle est une conique. Les tracés sont ceux du dessin à la main : le carré, ses diagonales, ses milieux, et les huit points, dont quatre sur les diagonales à `1/√2` du centre. La courbe est la projection du cercle lui-même, en 128 segments. Les cercles sont reconnus dans la maquette ; l'outil Cercle en pose d'autres sur une surface.

## Ombres

Soleil (rayons parallèles) ou lampe (rayons issus d'un point).

- **Ombre propre** : faces tournées à l'opposé de la lumière.
- **Ombre portée** : sur une face éclairée, un point est à l'ombre si une face est entre lui et la lumière. C'est le calcul des parties cachées, vu de la lumière.
- **Hachures** : droites tracées dans le plan de la face, donc elles aussi en perspective.
- **Contour** : les arêtes qui séparent une face éclairée d'une face à l'ombre sont portées sur les faces derrière elles.
- **Rayons** : pour le soleil, l'ombre d'une verticale fuit vers le pied, sur LH, du point de fuite des rayons ; pour une lampe, vers son aplomb sur le sol.

Les vitrages laissent passer la lumière. Dans une pièce dont on a coupé des murs, le soleil peut entrer par la coupe ou seulement par les fenêtres : c'est un réglage. Les ombres ont un bord net : la lumière diffuse et les reflets ne sont pas calculés.

## Cotes, textes et retouches

- Une **cote** mesure entre deux points de l'espace. Sa ligne, ses attaches et sa longueur sont calculées ; elle suit la vue.
- Un **texte** est posé sur une vue, avec ou sans ligne de rappel.
- Une **retouche** est un trait de la main ou un coup de gomme, sur une seule vue. Elle s'ajoute après le calcul : la géométrie ne change jamais, et supprimer la retouche rend le dessin d'origine. La gomme peut n'effacer que la construction.
