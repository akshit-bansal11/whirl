<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Un menu circulaire pour Windows qui s’ouvre sous le pointeur de votre souris : ouvrez des applis, lancez des commandes, agissez sur le texte sélectionné et convertissez des fichiers.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Dernière version"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Téléchargements totaux"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licence"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="Plateforme : Windows 10 et 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Site web"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Traduit avec l’aide de l’IA. Le <a href="../../README.md">README anglais</a> est le plus récent.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="La roue Whirl : de 1 à 10 éléments qui remplissent le cercle, pour les applis, dossiers, commandes et plus encore."></p>

## Pourquoi Whirl

Les choses que vous utilisez souvent sont à une touche et un geste de souris, où que se trouve votre pointeur. Maintenez **Alt+Q**, pointez et relâchez. Les fichiers que vous faites glisser peuvent être convertis dans un autre format sur la même roue, directement sur votre propre PC.

## Fonctionnalités

- Ouvrir des applis, des fichiers, des dossiers et des sites web, exécuter des commandes et actionner des raccourcis clavier.
- Sous-menus : un élément peut en contenir jusqu’à 10 autres, et chacun d’eux jusqu’à 5 sur un troisième niveau.
- Une roue différente pour le texte sélectionné, et une pour chaque appli de votre choix.
- Un convertisseur intégré : faites glisser des fichiers sur un format.
- Vos propres icônes. Les applis affichent leur propre icône et les sites web la leur.
- Une fenêtre de paramètres où la roue elle-même sert d’éditeur.

<details>
<summary><b>En savoir plus sur les fonctionnalités</b></summary>

- Utilisable à la souris ou au clavier. Tapez pour rechercher.
- Jusqu’à 8 roues du quotidien, entre lesquelles vous passez avec Page Up et Page Down, et jusqu’à 32 roues pour des applis individuelles. Une roue pour VS Code est incluse.
- Les actions difficiles à annuler, comme Restart (redémarrer), ne s’exécutent que tant que vous les maintenez enfoncées.
- Suit les thèmes à contraste élevé de Windows.
- Propose 143 icônes supplémentaires en plus du jeu de base.
- Vos propres icônes peuvent provenir d’un fichier SVG, de code SVG collé ou d’une image.
- Écrit en Rust. L’affichage passe directement par Windows, sans moteur web embarqué.

</details>

Mesuré sur les machines Windows de GitHub au commit `02d6440` : installateur 8.3 MB (8,330,304 octets), installé 29.8 MB (29,846,424 octets), 5.2 MB de mémoire privée au repos, la roue s’ouvre en 22.8 ms (médiane) et 24.2 ms (95 % des ouvertures). Les valeurs seront différentes sur votre PC.

## Installation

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

## Démarrage rapide

1. Maintenez **Alt+Q**. La roue s’ouvre à l’emplacement du pointeur.
2. Pointez sur un emplacement ou utilisez les flèches du clavier.
3. Relâchez pour le choisir. Un clic ou **Enter** fonctionne aussi. Les emplacements avec un sous-menu ouvrent un deuxième anneau.
4. Relâchez au centre, ou appuyez sur **Escape**, pour fermer la roue.
5. Sélectionnez du texte et maintenez de nouveau **Alt+Q**. Vous obtenez une roue dédiée à ce texte.

C’est le mode **Quick**. En mode **Manual**, à choisir sous **How to pick** dans les paramètres, vous appuyez une fois sur **Alt+Q**, puis vous cliquez.

Toutes les touches sont décrites dans le [guide d’utilisation](../USER-GUIDE.md#keys).

## Glisser pour convertir

1. Commencez à faire glisser un ou plusieurs fichiers dans l’Explorateur de fichiers. Gardez le bouton de la souris enfoncé.
2. Appuyez sur **Alt+Q**. La roue affiche les formats vers lesquels ces fichiers peuvent être convertis.
3. La roue prend les fichiers aussitôt : relâchez le bouton de la souris et choisissez un format.

Les nouveaux fichiers sont enregistrés à côté des originaux. Les originaux ne sont pas modifiés et rien n’est écrasé. Cela fonctionne avec les images, les PDF, les vidéos, l’audio, les sous-titres, les documents, les feuilles de calcul, les données, les archives, les livres numériques, les polices, les modèles 3D, les cartes, les contacts et les dessins. La [liste complète des formats](../USER-GUIDE.md#what-it-converts) et les limites se trouvent dans le guide d’utilisation.

## Agrandir des images

Rendez une image 2, 4, 8 ou 16 fois plus large et plus haute avec un modèle d’IA qui s’exécute sur votre PC. Téléchargez un modèle dans les paramètres, page **Add-ons** (Extensions), puis choisissez **Upscale** (Agrandir) sur la page **Tools** (Outils) de la roue de conversion. Il faut une carte graphique compatible avec Vulkan, et le résultat fait au plus 268 mégapixels.

## Télécharger depuis un lien

Faites glisser un lien et appuyez sur **Alt+Q** : la roue le prend. Enregistrez la vidéo en MP4, WEBM ou MKV, dans les qualités proposées par le lien, ou seulement l’audio en MP3, M4A ou Opus, ou ses sous-titres. Cela utilise yt-dlp, que vous téléchargez dans les paramètres, page **Add-ons**. Ne téléchargez que ce que vous avez le droit de télécharger ; beaucoup de sites l’interdisent dans leurs conditions.

## Paramètres

Faites un clic droit sur l’icône dans la zone de notification et choisissez **Settings** (Paramètres). Vous faites glisser une tuile, comme App, Website ou Submenu (sous-menu), sur un emplacement de la roue, vous déplacez les emplacements par glisser-déposer et vous en déposez un sur **Bin** (Corbeille) pour le retirer. Les fichiers, programmes et liens web peuvent aussi être déposés sur un emplacement. Vous pouvez également changer le raccourci, activer **Start with Windows** (Démarrer avec Windows) et définir comment les fichiers convertis sont enregistrés. Les modifications s’enregistrent automatiquement, et **Undo** (Annuler) annule les changements apportés à vos roues un par un.

Au premier lancement de Whirl, les applis présentes sur la roue qui ont l’icône par défaut ou un simple cercle reçoivent leur propre icône. Une icône que vous avez choisie n’est jamais remplacée.

## Documentation

- [Guide d’utilisation](../USER-GUIDE.md) : tout ce que vous pouvez faire.
- [Architecture](../ARCHITECTURE.md) : comment Whirl est construit.
- [Développement](../DEVELOPING.md) : compiler, tester et publier.
- [Journal des modifications](../../CHANGELOG.md) : ce que contient chaque version.

## Sécurité et confidentialité

- Pas de compte et pas de suivi. Whirl ne se met pas à jour tout seul ; les outils de téléchargement ont un bouton **Update** (Mettre à jour).
- Vos fichiers sont convertis et agrandis sur votre PC. Ils ne sont pas envoyés en ligne.
- Whirl se connecte de lui-même à Internet pour une seule chose : demander l’icône d’un site web que vous placez sur la roue, directement auprès de ce site. Vous pouvez désactiver cela.
- Une extension n’est récupérée que lorsque vous appuyez sur **Download** (Télécharger) ou **Update**. Un lien n’est interrogé qu’une fois que la roue l’a pris.
- **Search** (Rechercher) sur du texte sélectionné ouvre votre navigateur sur Google avec ce texte.
- `config.json` contient des commandes qui s’exécutent quand vous les choisissez. N’utilisez pas un fichier provenant d’une personne en qui vous n’avez pas confiance.

Les détails et la marche à suivre pour signaler un problème se trouvent dans [SECURITY.md](../../SECURITY.md).

## Désinstaller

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

- Icônes de la bibliothèque d'icônes du projet. Certaines sont redessinées d'après [Lucide](https://lucide.dev) (ISC), dont certaines parties proviennent de [Feather](https://github.com/feathericons/feather) (MIT).
- Le convertisseur utilise [FFmpeg](https://ffmpeg.org), sans modification, sous la licence GNU Lesser General Public License, version 2.1 ou ultérieure. Son code source est [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), et chaque version inclut les sources dans `Whirl-<version>-media-sources.zip`.
- FFmpeg est fourni avec LAME, libopus, libvorbis, libogg, libvpx, libwebp, dav1d, zlib et l’environnement d’exécution mingw-w64, chacun sous sa propre licence.
- Les extensions ne font pas partie de l’installateur ; vous les téléchargez dans les paramètres. Il s’agit de yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), des modèles Real-ESRGAN (BSD-3-Clause) et de 4xHFA2k par Philip Hofmann (CC BY 4.0, converti en ncnn).
- Toutes les autres licences se trouvent dans `THIRD-PARTY-NOTICES.txt`, installé avec Whirl. L’élément **Licences** du menu de la zone de notification permet de l’ouvrir.
- Whirl s’inspire de Kando et d’Arc. Il n’est affilié ni approuvé par aucun des deux, ni par Microsoft. Windows est une marque déposée de Microsoft.
