# Montrer sur un iPad

`Projet > Montrer sur un iPad…` sur l'ordinateur, ou l'outil MCP `show_on_tablet`. L'iPad, un téléphone ou un autre ordinateur du même Wi-Fi vise le carré avec son appareil photo, ou tape l'adresse, et voit le dessin changer en direct.

## Ce que fait l'iPad

- **On n'y touche pas** : il montre exactement le projet de l'ordinateur, vue comprise.
- **Dès qu'on y change quelque chose**, ses vues restent les siennes. Seule la maquette suit encore : un mur déplacé dans BIMCraft arrive sur l'ordinateur, puis sur l'iPad. `Revenir au dessin de l'ordinateur` reprend tout, et s'annule.
- Un autre projet ouvert sur l'iPad n'est jamais remplacé.
- L'ordinateur se tait ou s'arrête : l'iPad le dit, garde ce qu'il montre, et reprend tout seul quand l'ordinateur répond.

## Pourquoi l'ordinateur donne aussi la page

Un navigateur interdit à une page de la version web (`https`) de parler à un ordinateur du réseau (`http`). La page est donc livrée avec le programme, dans `ipad.zip`, et servie par lui.

Conséquences, dues au navigateur : sur cette page rien n'est gardé d'une fois à l'autre et rien ne marche hors ligne (utiliser la version web pour cela, ou `Enregistrer…`), et le dessin passe par WebGL 2 au lieu de WebGPU, sans différence visible.

## Sécurité

- Rien n'est montré tant qu'on ne le demande pas, et plus rien après `Ne plus montrer` ou la fermeture.
- L'adresse contient un code de 10 signes tiré au hasard à chaque fois (50 bits). Sans lui, toute demande reçoit la même réponse vide.
- L'ordinateur ne fait que donner : aucune adresse ne permet de changer le projet.
- Le Wi-Fi n'est pas chiffré par nous : sur un réseau public, d'autres pourraient lire ce qui passe. À utiliser chez soi ou à l'agence.
- Windows demande une fois s'il autorise PERSPECTIVA sur le réseau : accepter pour les réseaux privés.

## Dans le code

`perspectiva-share` sert, sur le port 7980 ou un autre s'il est pris : `/<code>/` la page, `/<code>/state?have=N` le projet dès qu'il n'est plus à la révision N (la demande attend jusqu'à 20 secondes), `/<code>/model/<empreinte>` la maquette, qui ne repart que si elle a changé. `Mirror`, dans `perspectiva-project`, décide de ce que l'iPad prend.

Essayer sans installer : `trunk build --release` dans `apps/perspectiva-web`, mettre le contenu de `dist` à la racine d'un zip, et donner son chemin par la variable `PERSPECTIVA_IPAD`.
