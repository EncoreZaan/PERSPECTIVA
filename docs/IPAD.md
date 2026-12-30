# PERSPECTIVA sur un iPad

| | Installer | Fichiers | Puissance |
| --- | --- | --- | --- |
| **Application** (iPadOS 16 ou plus) | avec votre compte Apple, voir ci-dessous | app Fichiers, et « Partager » d'une autre app | celle de l'iPad : tous les cœurs du processeur pour le dessin, les ombres et les maquettes, et sa partie graphique par Metal pour la 3D et les traits |
| **Version web**, dans Safari | rien : https://encorezaan.github.io/PERSPECTIVA/, puis Partager → Sur l'écran d'accueil | app Fichiers | un seul cœur du processeur ; partie graphique par WebGPU, sinon WebGL 2 |
| **Dessin d'un ordinateur, en direct** | rien : viser le carré que montre l'ordinateur | ceux de l'ordinateur | comme la version web |

Dans les trois cas, l'iPad calcule lui-même : aucun projet ne part sur un serveur.

## L'application

`PERSPECTIVA-iPad.ipa`, dans chaque [version publiée](https://github.com/EncoreZaan/PERSPECTIVA/releases/latest). Même interface et même moteur que sur ordinateur, sans réseau. Elle lit aussi BIMCraft, IFC et Revit : le moteur de BIMCraft est dedans.

### L'installer

Apple n'accepte sur un iPad que des applications signées par un compte Apple. Celle-ci n'est signée par personne : c'est vous qui la signez, avec le vôtre.

**Depuis Windows ou Mac, avec un compte Apple gratuit** :

1. Télécharger `PERSPECTIVA-iPad.ipa`.
2. Installer [Sideloadly](https://sideloadly.io), un outil gratuit fait par d'autres, qui signe et installe. Il demande le compte Apple : en utiliser un à part si vous préférez.
3. Relier l'iPad par câble, y déposer le fichier, valider.
4. Sur l'iPad : Réglages → Confidentialité et sécurité → Mode développeur, l'activer et redémarrer ; puis Réglages → Général → VPN et gestion de l'appareil, faire confiance à votre compte.

Apple limite les comptes gratuits à **7 jours** : l'application ne s'ouvre plus ensuite tant qu'elle n'est pas signée de nouveau, ce que Sideloadly peut faire seul quand l'ordinateur est allumé. Les projets restent.

**Sans cette limite** : un compte développeur Apple (99 € par an environ) permet un an par signature, ou l'installation par TestFlight et l'App Store. Il faut alors ce compte pour publier : c'est à décider.

### Avec les doigts et l'Apple Pencil

En portrait, en paysage et en partage d'écran. Ces gestes valent aussi dans Safari.

| Geste | Effet |
| --- | --- |
| Un doigt | choisit, tire, ou dessine avec l'outil en main |
| Deux doigts | déplacent et agrandissent la feuille, le plan ou la 3D, quel que soit l'outil |
| Toucher à deux doigts | annule ; à trois doigts, rétablit |
| Un doigt qui monte ou descend dans un panneau | le fait défiler, même s'il part d'un curseur : pour régler, glisser de côté |
| Apple Pencil | dessine et gomme ; la main posée sur l'écran est ignorée |

- Dès que le Pencil a servi, un doigt seul déplace la feuille et seul le Pencil dessine. `Dessiner aussi au doigt` change cela.
- `Suivre la pression` : plus le Pencil appuie, plus le trait est épais. L'épaisseur choisie est celle d'une écriture normale.
- `Agrandir` donne au dessin la place du plan, ou celle des réglages en portrait.
- Dans l'application, le Pencil tenu au-dessus de l'écran montre déjà où il va toucher. Pas fait : son double-toucher, son pincement et son inclinaison.

### Avec un Magic Keyboard, un trackpad ou une souris

| Geste ou touche | Effet |
| --- | --- |
| Pointeur | montre ce qu'il survole ; le clic fait ce que fait le doigt, le clic secondaire tenu déplace |
| Deux doigts sur le trackpad | déplacent la feuille, le plan ou la 3D ; font défiler les réglages, avec l'élan |
| Pincer sur le trackpad | agrandit autour du pointeur |
| Molette d'une souris | agrandit |
| ⌘Z, ⇧⌘Z ou ⌘Y | annule, rétablit |
| ⌘O, ⌘S | ouvre, enregistre |
| ⌘C, ⌘X, ⌘V | copie, coupe, colle dans un champ |
| Échap, ou ⌘. | pose l'outil |
| ← → | recule ou avance dans le pas à pas ; dans un champ, déplace le curseur |
| Effacer | retire ce qui est choisi sur le dessin |

Les lettres sont celles écrites sur les touches, en AZERTY comme en QWERTY. Avec un clavier branché, celui de l'écran ne s'affiche pas et les champs restent en place. Les raccourcis valent aussi sur ordinateur, avec Ctrl.

### Ses fichiers

- `Ouvrir…` et `Enregistrer…` passent par l'app Fichiers : iPad, iCloud Drive, clé USB.
- Depuis une autre application : Partager → PERSPECTIVA. Le fichier est copié, l'original n'est pas touché.
- Le dernier projet revient au démarrage.
- Pas dans l'application : le lien avec BIMCraft et SketchCraft ouverts, les outils pour les IA, et suivre le dessin d'un ordinateur (Safari le fait).

### Dans le code

`apps/perspectiva-ipad` est un espace de travail à part, comme `converters/bimc` : le moteur de BIMCraft demande beaucoup de temps et de mémoire, et rien d'autre ne doit l'attendre. `perspectiva-platform` choisit les fichiers par `robius-file-picker`, et regarde chaque seconde `Documents/Inbox`, où iPadOS pose ce que donnent les autres applications.

Les doigts et le stylet passent par `perspectiva-ui/src/hands.rs`, avant egui : lui prend le premier contact pour une souris, donc la paume pour le crayon. Le stylet se reconnaît à la pression qu'il dit, que les doigts ne disent pas. Sous Android, où un doigt peut en dire une, les deux se valent.

`apps/perspectiva-ipad/src/desk.rs` demande au système ce que `winit` 0.30 laisse de côté : touches, pointeur, défilement, pincement, hauteur du clavier. Son contrôleur se place entre la fenêtre et la vue de `winit`, qui lui laisse donc les touches dont elle ne fait rien ; les gestes s'ajoutent à cette vue et refusent les contacts, laissés à `winit`. À retirer le jour où `winit` le fera. Aucun bloc `unsafe` : les macros d'`objc2` déclarent les appels, et ces déclarations sont à relire comme si c'en était un.

`.github/workflows/ipad.yml` fabrique l'application et l'essaie sur un iPad Pro 13 pouces simulé, avec des images : `touch.py` donne les doigts et les touches, `pointer/` le pointeur, avec l'outil d'essai d'Apple, le seul à en donner un. Vérifier le code sans Mac : `cargo check --no-default-features --target aarch64-apple-ios` dans `apps/perspectiva-ipad`.

# Montrer le dessin d'un ordinateur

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
