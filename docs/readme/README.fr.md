<!-- source: sha256:c39565116053 -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Un menu circulaire pour Windows, macOS et Linux qui s'ouvre sous le pointeur de la souris : ouvrez des applications, lancez des commandes, agissez sur le texte sélectionné et convertissez des fichiers.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Dernière version"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Téléchargements totaux"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licence"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="Plateformes : Windows, macOS, Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Site web"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Traduit avec l’aide de l’IA. Le <a href="../../README.md">README anglais</a> est le plus récent.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="La roue Whirl : de 1 à 10 éléments qui remplissent le cercle, pour les applis, dossiers, commandes et plus encore."></p>

## Pourquoi Whirl

Ce que vous utilisez souvent est à une touche et un mouvement, où que soit le pointeur. Maintenez **Alt+Q** (**Option+Q** sur un Mac), pointez, puis relâchez. Les fichiers que vous faites glisser peuvent changer de format sur la même roue, sur votre propre ordinateur.

## Fonctions

- Ouvrir des applications, des fichiers, des dossiers et des sites web, lancer des commandes et envoyer des raccourcis.
- Une roue contient de 1 à 10 éléments, qui remplissent le cercle. Un élément peut en ouvrir jusqu'à 10, et chacun d'eux jusqu'à 5 sur un troisième niveau.
- Les chiffres 1 à 9 et 0 choisissent les dix places.
- Convertisseur intégré : faites glisser des fichiers sur un format.
- Une roue différente pour le texte sélectionné et une pour chaque application de votre choix.
- Des icônes en trois épaisseurs de trait, vos propres icônes et celles de vos sites ; sous Windows et macOS, aussi celles de vos applications.
- Une fenêtre de réglages où la roue elle-même est l'éditeur, et le groupe **Look** (apparence) pour la police, les tailles et l'épaisseur des icônes.

<details>
<summary><b>En savoir plus sur les fonctions</b></summary>

- À la souris ou au clavier. Tapez pour chercher.
- Jusqu'à 8 roues de tous les jours, que vous changez avec Page Up et Page Down, et jusqu'à 32 roues propres à une application. Sous Windows, une roue pour VS Code est fournie.
- Les actions difficiles à annuler, comme Restart (redémarrer), ne s'exécutent que tant que vous les maintenez.
- Vos icônes peuvent venir d'un fichier SVG, de code SVG collé ou d'une image.
- Écrit en Rust. Whirl dessine lui-même sa roue : il n'y a donc aucun moteur web à l'intérieur.

</details>

<p align="center"><img src="../../assets/editor.png" width="720" alt="La fenêtre de réglages sous Windows : la roue elle-même est l'éditeur."></p>

<p align="center"><img src="../../assets/look.png" width="390" alt="Le groupe Look sous Windows : aperçu de la roue avec police, taille du texte, taille de la roue, taille et épaisseur des icônes."> <img src="../../assets/converter.png" width="390" alt="La roue du convertisseur pour une image JPG, avec les formats possibles."></p>

Mesuré sur les machines Windows de GitHub au commit `4739d12` : installeur de 8.5 MB (8,468,848 octets), 30.3 MB installé (30,301,409 octets), 5.1 MB de mémoire privée au repos, et la roue s'ouvre en 17.6 ms (médiane de 11 ouvertures ; la première après le démarrage a pris 85.5 ms). Les valeurs seront différentes sur votre PC. Il n'existe pas de tels chiffres pour macOS ni Linux.

## Installation

Les versions macOS et Linux n'ont été vérifiées que par des tests automatiques, pas par des personnes sur de vraies machines. Les trois systèmes ont la même fenêtre de réglages, où la roue elle-même est l'éditeur.

### Windows

Whirl nécessite Windows 10 (version 1607 ou ultérieure) ou Windows 11, en 64 bits.

1. Téléchargez `Whirl-<version>-x64-setup.exe` depuis la [page des versions](https://github.com/akshit-bansal11/whirl/releases/latest).
2. Lancez-le. L’installateur n’est pas signé numériquement, donc Windows peut afficher **Windows a protégé votre ordinateur**. Cela signifie que Windows ne connaît pas l’éditeur. Si vous faites confiance au fichier, choisissez **Informations complémentaires**, puis **Exécuter quand même**.

Il s’installe uniquement pour votre compte utilisateur et ne demande pas de droits administrateur. Whirl apparaît ensuite dans la zone de notification, à côté de l’horloge. Cliquez sur son icône pour ouvrir la roue, ou faites un clic droit pour afficher le menu. Si une ancienne version de Whirl est en cours d’exécution, quittez-la depuis ce menu avant d’installer.

Pour vérifier le fichier avant, comparez son empreinte avec la ligne correspondante dans `SHA256SUMS` de la même version :

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

Avec la [CLI GitHub](https://cli.github.com), vous pouvez aussi vérifier que le fichier a bien été compilé par ce dépôt :

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

### macOS

Whirl nécessite macOS 11 ou plus récent, sur Apple silicon ou Intel. Téléchargez `Whirl-<version>-macos-universal.dmg` depuis la [page des versions](https://github.com/akshit-bansal11/whirl/releases/latest) et faites glisser **Whirl** dans **Applications**.

Whirl n'est pas notarié par Apple : macOS ne l'ouvre donc pas directement. Si vous faites confiance au fichier :

1. Essayez d'ouvrir Whirl, puis fermez l'avertissement. Ne placez pas Whirl dans la corbeille.
2. Ouvrez **Réglages Système**, puis **Confidentialité et sécurité**.
3. Faites défiler, cliquez sur **Ouvrir quand même**, puis sur **Ouvrir**.

Plus de détails dans [Installer Whirl sur macOS](../INSTALL-MACOS.md).

### Linux

Il existe des fichiers `.deb`, `.rpm` et `.tar.gz` pour x64 et arm64. Whirl fonctionne sous X11, et sous Wayland avec KDE Plasma, GNOME ou sway, où certaines actions ne marchent pas encore. Voir [Installer Whirl sur Linux](../INSTALL-LINUX.md).

## Démarrage rapide

1. Maintenez **Alt+Q**. La roue s’ouvre à l’emplacement du pointeur.
2. Pointez un élément, utilisez les flèches ou tapez son numéro (1 à 9, et 0 pour le dixième).
3. Relâchez pour le choisir. Un clic ou **Enter** fonctionne aussi. Un élément avec un sous-menu ouvre un second anneau.
4. Relâchez au centre, ou appuyez sur **Escape**, pour fermer la roue.
5. Sélectionnez du texte et maintenez de nouveau **Alt+Q**. Vous obtenez une roue dédiée à ce texte.

C’est le mode **Quick**. En mode **Manual**, à choisir sous **How to pick** dans les paramètres, vous appuyez une fois sur **Alt+Q**, puis vous cliquez.

Toutes les touches sont décrites dans le [guide d’utilisation](../USER-GUIDE.md#keys).

## Glisser pour convertir

1. Commencez à faire glisser un ou plusieurs fichiers dans votre gestionnaire de fichiers. Gardez le bouton de la souris enfoncé.
2. Appuyez sur **Alt+Q**. La roue affiche les formats vers lesquels ces fichiers peuvent être convertis.
3. Relâchez le bouton de la souris et choisissez un format. Sur un Mac, et sous Linux avec Wayland, déplacez d'abord un peu le pointeur pour que la roue voie les fichiers.

Les nouveaux fichiers sont enregistrés à côté des originaux. Les originaux ne sont pas modifiés et rien n’est écrasé. Cela fonctionne avec les images, les PDF, les vidéos, l’audio, les sous-titres, les documents, les feuilles de calcul, les données, les archives, les livres numériques, les polices, les modèles 3D, les cartes, les contacts et les dessins. La [liste complète des formats](../USER-GUIDE.md#what-it-converts) et les limites se trouvent dans le guide d’utilisation.

## Agrandir des images

Sous Windows, macOS et Linux x64. Rendez une image 2, 4, 8 ou 16 fois plus large et plus haute avec un modèle d'IA qui tourne sur votre PC. Téléchargez un modèle dans les réglages, page **Add-ons** (modules), puis choisissez **Upscale** (agrandir) sur la page **Edit** (modifier) de la roue du convertisseur. Il faut une carte graphique compatible Vulkan, et le résultat fait au plus 268 mégapixels.

## Télécharger depuis un lien

Faites glisser un lien et appuyez sur **Alt+Q** : la roue le prend. Enregistrez la vidéo en MP4, WEBM ou MKV, dans les qualités proposées par le lien, ou seulement le son en MP3, M4A ou Opus, ou ses sous-titres. Cela utilise yt-dlp, que vous téléchargez dans les réglages, page **Add-ons**. Ne téléchargez que ce que vous avez le droit de télécharger ; beaucoup de sites l'interdisent dans leurs conditions.

## Paramètres

Ouvrez le menu de l'icône de la zone de notification (celle de la barre des menus sur un Mac) et choisissez **Settings** (réglages). Vous faites glisser une tuile, comme App, Website ou Submenu (sous-menu), sur la roue, ou appuyez sur **Add item** (ajouter un élément), vous déplacez les éléments en les faisant glisser et en déposez un sur **Bin** (corbeille) pour le retirer. Fichiers, programmes et liens web peuvent aussi être déposés sur la roue. Sous **Look**, page **General**, vous réglez la police, la taille du texte, la taille de la roue, la taille des icônes et leur épaisseur. Vous pouvez aussi changer le raccourci, activer **Start with Windows** (démarrer avec Windows ; sous macOS et Linux, **Start at login**) et choisir comment les fichiers convertis sont enregistrés. Les changements sont enregistrés automatiquement, et **Undo** (annuler) revient sur les changements de vos roues un par un.

Sous Windows, au premier lancement de Whirl, les applications de la roue qui ont l'icône standard ou un simple cercle reçoivent leur propre icône. Une icône que vous avez choisie n'est jamais remplacée.

## Documentation

- [Guide d’utilisation](../USER-GUIDE.md) : tout ce que vous pouvez faire.
- [Architecture](../ARCHITECTURE.md) : comment Whirl est construit.
- [Développement](../DEVELOPING.md) : compiler, tester et publier.
- [Journal des modifications](../../CHANGELOG.md) : ce que contient chaque version.

## Sécurité et confidentialité

- Pas de compte et pas de suivi. Whirl ne se met pas à jour tout seul ; les outils de téléchargement ont un bouton **Update** (Mettre à jour).
- Vos fichiers sont convertis sur votre ordinateur. Ils ne sont pas envoyés en ligne.
- Whirl ne se connecte de lui-même que pour une chose : l'icône d'un site web que vous avez mis sur la roue, demandée à ce site. Vous pouvez le désactiver dans les réglages.
- Une extension n’est récupérée que lorsque vous appuyez sur **Download** (Télécharger) ou **Update**. Un lien n’est interrogé qu’une fois que la roue l’a pris.
- **Search** (Rechercher) sur du texte sélectionné ouvre votre navigateur sur Google avec ce texte.
- `config.json` contient des commandes qui s’exécutent quand vous les choisissez. N’utilisez pas un fichier provenant d’une personne en qui vous n’avez pas confiance.

Les détails et la marche à suivre pour signaler un problème se trouvent dans [SECURITY.md](../../SECURITY.md).

## Désinstaller

Pour macOS et Linux, voyez les pages d'installation ci-dessus. Sous Windows :

1. Faites un clic droit sur l’icône dans la zone de notification et choisissez **Quit** (Quitter).
2. Ouvrez les **Paramètres** de Windows, puis **Applications**, puis **Applications installées**.
3. Trouvez **Whirl** et choisissez **Désinstaller**.

Vos paramètres sont conservés. Pour les supprimer aussi, effacez le dossier `%APPDATA%\Whirl`.

## Contribuer

- Un bug ou quelque chose que Whirl devrait faire : [ouvrez un ticket](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- Un problème de sécurité : signalez-le en privé, comme indiqué dans [SECURITY.md](../../SECURITY.md).
- Code : lisez [CONTRIBUTING.md](../../CONTRIBUTING.md). Tout le monde respecte le [code de conduite](../../CODE_OF_CONDUCT.md).

## Soutenir

Whirl est gratuit. S’il vous est utile et que vous souhaitez le montrer financièrement, il existe trois moyens :

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, de partout.
- **[PayPal](https://paypal.me/AkshitBansal141)**, de partout.
- **UPI**, depuis n’importe quelle application UPI en Inde : `artistbansal2004@okaxis`

Une étoile, un signalement de bug ou en parler autour de vous aide tout autant.

## Licence

[MIT](../../LICENSE).

## Crédits

- Les icônes viennent de la bibliothèque d'icônes du projet, sous licence MIT.
- Le texte du site web est composé en [Geist et Geist Mono](https://github.com/vercel/geist-font), sous la SIL Open Font License 1.1 ([texte](../../site/fonts/LICENSE-Geist.txt)).
- Le convertisseur utilise [FFmpeg](https://ffmpeg.org), sans modification, sous la licence GNU Lesser General Public License, version 2.1 ou ultérieure. Son code source est [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), et chaque version inclut les sources dans `Whirl-<version>-media-sources.zip`.
- FFmpeg est accompagné d'autres bibliothèques, chacune sous sa propre licence.
- Les extensions ne font pas partie de l’installateur ; vous les téléchargez dans les paramètres. Il s’agit de yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), des modèles Real-ESRGAN (BSD-3-Clause) et de 4xHFA2k par Philip Hofmann (CC BY 4.0, converti en ncnn).
- Sous Linux, la vidéo H.264 est créée avec la bibliothèque OpenH264 de Cisco, une extension que vous téléchargez sur la page **Add-ons**. OpenH264 Video Codec provided by Cisco Systems, Inc. Elle est sous licence BSD, avec la licence de brevet H.264 de Cisco pour un usage personnel et non rémunéré.
- Toutes les autres licences se trouvent dans `THIRD-PARTY-NOTICES.txt`, installé avec Whirl. L’élément **Licences** du menu de la zone de notification permet de l’ouvrir.
- Whirl s'inspire de Kando et d'Arc. Il n'est ni affilié à eux, ni à Microsoft, ni à Apple, ni approuvé par eux. Windows est une marque de Microsoft, macOS d'Apple et Linux de Linus Torvalds.
