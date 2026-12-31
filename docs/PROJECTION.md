# Projection

## De l'espace au tableau

Pour une direction de regard d'azimut *h* et d'inclinaison *p* :

```
avant  = (cos p · cos h, cos p · sin h, sin p)
droite = (sin h, −cos h, 0)
haut   = droite × avant
```

Un point *P* a pour coordonnées d'observateur `X = (P−œil)·droite`, `Y = (P−œil)·haut`, `Z = (P−œil)·avant`, et pour image

```
x = f · X / Z      y = f · Y / Z
```

en millimètres sur un tableau de 36 mm de large (les focales se lisent donc comme en 24 × 36), l'origine étant le point principal. `f = 18 / tan(champ / 2)`, soit 38,6 mm à 50°.

## Points de fuite

L'image d'une droite de direction *d* tend vers `f · (d·droite, d·haut) / (d·avant)`. Si `|d·avant| ≤ 10⁻⁹`, les images restent parallèles : pas de point de fuite.

Le type de perspective est le nombre de directions du volume (largeur, profondeur, hauteur) qui ont un point fini :

- face à un mur : la profondeur seule → 1 point, confondu avec le point principal ;
- en oblique, regard horizontal → 2 points sur l'horizon. À 45° ils sont à ±f du point principal ;
- en plongée → 3 points.

## Horizon

C'est l'image des directions horizontales. Regard horizontal : `y = 0`. En plongée de *p* : `y = −f · tan p`. Tout point situé à hauteur d'œil se projette dessus.

## Décentrement

Déplacer la fenêtre sur le tableau recadre sans incliner le regard : les verticales restent verticales et les points de fuite ne bougent pas. C'est l'équivalent d'un objectif à décentrement.

## Plan de coupe

Rien n'est dessiné à moins de `cut` mètres de l'œil, mesurés selon le regard. Les faces traversées y laissent un trait de coupe. En vue frontale « coupée », ce plan passe juste devant le mur de dos.

## Pièce ouverte et cadrage

Vue du dehors, la pièce est ouverte par les plans de ses murs tournés vers l'œil. Pour la cadrer, on cherche dans la direction choisie le point le plus proche d'où ses huit sommets tiennent dans le cadre : dans le repère du regard, chaque sommet impose une distance minimale et le maximum des quatre bords donne la position. Le cadrage vertical se fait par décentrement. La hauteur de l'œil n'est jamais modifiée.

## Tableau et mesures

La ligne de terre (LT) est l'intersection du sol et d'un plan du tableau passant par la verticale la plus éloignée de la pièce, ou la plus proche d'un volume vu de l'extérieur. Sur ce plan, 1 m mesure `f / distance` millimètres : les graduations de LT et la verticale qui s'y trouve sont en vraie grandeur.

Les points de distance (D1, D2) sont les points de fuite des diagonales à 45° des axes du volume : ils reportent une largeur mesurée en profondeur. De face, ils s'appellent 45G et 45D ; voir [CONSTRUCTION](CONSTRUCTION.md), « Carrés et diagonales ».

## Exemple vérifiable à la main

Pièce de 5 × 4 × 2,5 m, vue frontale nord, œil à 1,60 m, champ 50° : `f = 38,6 mm`. Le mur du fond est à 9,83 m de l'œil ; 1 m y mesure donc 3,93 mm au tableau et le mur 19,6 mm de large. PF1 est en (0 ; 0), à 1,60 m du sol dans l'échelle de chaque plan frontal.
