# Produit

**Pour qui** : étudiant·es et professionnel·les de l'architecture d'intérieur.

**Quoi** : partir d'une scène 3D complète et obtenir un dessin de perspective juste, propre à imprimer ou à reprendre, dont la construction est visible et explicable.

**Pourquoi ce n'est pas une capture d'écran 3D** : le résultat est un dessin vectoriel hiérarchisé, avec sa construction, à l'échelle du papier, et un pas-à-pas coté pour le refaire à la main.

## Parcours

Ouvrir sa maquette BIMCraft → elle est dessinée → placer des caméras sur le plan → de face ou à 45°, hauteur de l'œil → exporter. Rien d'autre n'est nécessaire ; le reste est replié sous « Réglages fins ».

La caméra se place comme dans Revit : un clic pour l'œil, un clic pour la cible, puis on tire l'un ou l'autre. Une visée à moins de 4° d'un mur, ou de 45° avec lui, y est ramenée exactement : sans cela, une vue « de face » aurait un second point de fuite très loin.

## Principes

- Local d'abord : aucun compte, aucun envoi. Un éventuel cloud sera facultatif.
- Géométrie déterministe : mêmes données, même dessin.
- Orientation et champ de vision sont deux réglages distincts. « 45° » désigne l'orientation.

## Valeurs de départ

| Réglage | Valeur | Limites |
| --- | --- | --- |
| Hauteur d'œil | 1,60 m | 0,05 à 100 m, raccourcis 1,20, 1,60, 2,00 et 3,00 m |
| Champ de vision horizontal | 50° | 20 à 100° dans l'interface |
| Cadre | 1,414 (A4) | libre |
| Vue plongeante | −20° | ±85° |

## Vues

- **1 point** : face à un mur. Par défaut la pièce est coupée pour se voir entière ; « Observateur dans la pièce » garde un point de vue réel, forcément plus serré.
- **2 points** : angle de 1 à 89° avec un mur, regard horizontal, verticales verticales. Par défaut l'œil recule hors de la pièce, les deux murs de devant sont coupés et la pièce se voit entière. Le cadrage vertical se fait par décentrement, sans incliner le regard.
- **3 points** : le regard s'incline, les verticales fuient.

Le nombre de points de fuite affiché est **compté** dans la projection, pas déduit du bouton choisi.

## Niveaux de construction

| Niveau | Montre |
| --- | --- |
| Simplifié | contours, coupe, LH, PF |
| Intermédiaire | + fuyantes, ligne de terre, quadrillage du sol |
| Complet | tous les traits : + points de distance et de mesure, œil rabattu, plans inclinés, cercles, hauteurs, axes, arêtes cachées… |

Le plan de construction, avec l'observateur et ses rayons, se met sur le dessin ou non par une case à part. « Pas à pas » refait le dessin étape par étape à l'écran ; les planches de construction le font sur papier.

« Proposer des points de vue » dessine la vue vers chaque côté et chaque angle, compte les objets dont au moins un quart des traits se voient, et garde les trois meilleures.

« Tous les traits » montre tout d'un coup, croquis de plan et plan compris, et le même bouton rend les réglages d'avant. À côté, un curseur pour l'opacité de la construction (0 à 200 %) et un pour celle du dessin fini.

Les 42 calques se règlent ensuite un par un ou par groupe : visibilité, opacité, couleur, épaisseur, tirets. Liste et méthode : [CONSTRUCTION](CONSTRUCTION.md).
