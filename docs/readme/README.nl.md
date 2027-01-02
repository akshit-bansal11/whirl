<!-- source: sha256:c39565116053 -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Een rond menu voor Windows, macOS en Linux dat opent bij je muisaanwijzer: open apps, voer opdrachten uit, doe iets met geselecteerde tekst en converteer bestanden.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Nieuwste release"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Totaal aantal downloads"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licentie"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="Platforms: Windows, macOS, Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Website"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Vertaald met behulp van AI. De <a href="../../README.md">Engelse README</a> is de nieuwste versie.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Het Whirl-wiel: 1 tot 10 items die de cirkel vullen, voor apps, mappen, opdrachten en meer."></p>

## Waarom Whirl

Wat je vaak gebruikt is één toetsdruk en één beweging ver, waar je aanwijzer ook staat. Houd **Alt+Q** ingedrukt (**Option+Q** op een Mac), wijs aan en laat los. Bestanden die je versleept, zet je op hetzelfde wiel om naar een ander formaat, op je eigen computer.

## Functies

- Open apps, bestanden, mappen en websites, voer opdrachten uit en druk sneltoetsen in.
- Een wiel heeft 1 tot 10 items, die de cirkel vullen. Een item kan er tot 10 openen, en elk daarvan tot 5 op een derde niveau.
- De cijfers 1 tot 9 en 0 kiezen de tien plaatsen.
- Ingebouwde converter: sleep bestanden op een formaat.
- Een ander wiel voor geselecteerde tekst, en een voor elke app die je kiest.
- Pictogrammen in drie lijndiktes, je eigen pictogrammen en die van je websites; op Windows en macOS ook die van je apps.
- Een instellingenvenster waarin het wiel zelf de editor is, en de groep **Look** (uiterlijk) voor lettertype, groottes en lijndikte.

<details>
<summary><b>Meer over de functies</b></summary>

- Te bedienen met muis of toetsenbord. Typ om te zoeken.
- Tot 8 alledaagse wielen, waartussen je wisselt met Page Up en Page Down, en tot 32 wielen voor afzonderlijke apps. Op Windows zit er een wiel voor VS Code bij.
- Acties die moeilijk terug te draaien zijn, zoals Restart (opnieuw opstarten), lopen alleen zolang je ze ingedrukt houdt.
- Eigen pictogrammen kunnen uit een SVG-bestand, geplakte SVG-code of een afbeelding komen.
- Geschreven in Rust. Whirl tekent zijn wiel zelf, er zit dus geen webengine in.

</details>

<p align="center"><img src="../../assets/editor.png" width="720" alt="Het instellingenvenster op Windows: het wiel zelf is de editor."></p>

<p align="center"><img src="../../assets/look.png" width="390" alt="De groep Look op Windows: voorbeeld van het wiel met lettertype, lettergrootte, wielgrootte, pictogramgrootte en lijndikte."> <img src="../../assets/converter.png" width="390" alt="Het converterwiel voor een JPG-afbeelding, met de mogelijke formaten."></p>

Gemeten op de Windows-machines van GitHub bij commit `4739d12`: installatieprogramma 8.5 MB (8,468,848 bytes), geïnstalleerd 30.3 MB (30,301,409 bytes), 5.1 MB privégeheugen in rust, en het wiel opent in 17.6 ms (mediaan van 11 keer openen; de eerste keer na het starten duurde 85.5 ms). Op jouw pc zal het anders zijn. Voor macOS en Linux zijn er zulke cijfers niet.

## Installeren

De versies voor macOS en Linux zijn alleen met automatische tests gecontroleerd, niet door mensen op echte computers. Alle drie hebben hetzelfde instellingenvenster, waarin het wiel zelf de editor is.

### Windows

Whirl vereist 64-bits Windows 10, versie 1607 of nieuwer, of Windows 11.

1. Download `Whirl-<version>-x64-setup.exe` van de [releases-pagina](https://github.com/akshit-bansal11/whirl/releases/latest).
2. Voer het bestand uit. Het installatiebestand is niet digitaal ondertekend (code-signed), waardoor Windows **Windows heeft uw pc beveiligd** kan tonen. Dit betekent dat Windows de uitgever niet kent. Als je het bestand vertrouwt, kies je **Meer informatie** en daarna **Toch uitvoeren**.

Het wordt alleen voor jouw gebruiker geïnstalleerd en vraagt niet om beheerdersrechten. Whirl staat daarna in het systeemvak, naast de klok. Klik op het pictogram om het wiel te openen, of klik met de rechtermuisknop voor het menu. Als er al een oudere Whirl draait, sluit die dan eerst via dat menu voordat je installeert.

Wil je het bestand eerst controleren, vergelijk dan de vingerafdruk met de regel in `SHA256SUMS` van dezelfde release:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

Met de [GitHub CLI](https://cli.github.com) kun je ook controleren of het bestand door deze repository is gebouwd:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

### macOS

Whirl heeft macOS 11 of nieuwer nodig, op Apple silicon of Intel. Download `Whirl-<version>-macos-universal.dmg` van de [releasepagina](https://github.com/akshit-bansal11/whirl/releases/latest) en sleep **Whirl** naar **Programma's**.

Apple heeft Whirl niet genotariseerd, dus macOS opent het niet meteen. Vertrouw je het bestand:

1. Probeer Whirl te openen en sluit de waarschuwing. Verplaats Whirl niet naar de prullenmand.
2. Open **Systeeminstellingen** en dan **Privacy en beveiliging**.
3. Scrol omlaag, klik op **Open toch** en dan op **Open**.

Meer in [Whirl installeren op macOS](../INSTALL-MACOS.md).

### Linux

Er zijn `.deb`-, `.rpm`- en `.tar.gz`-bestanden voor x64 en arm64. Whirl draait op X11, en op Wayland met KDE Plasma, GNOME of sway, waar sommige acties nog niet werken. Zie [Whirl installeren op Linux](../INSTALL-LINUX.md).

## Snel starten

1. Houd **Alt+Q** ingedrukt. Het wiel opent bij je muisaanwijzer.
2. Wijs een item aan, gebruik de pijltoetsen of druk op zijn nummer (1 tot 9, en 0 voor het tiende).
3. Laat los om het te kiezen. Een klik of **Enter** werkt ook. Een item met een submenu opent een tweede ring.
4. Laat in het midden los, of druk op **Escape**, om het wiel te sluiten.
5. Selecteer wat tekst en houd opnieuw **Alt+Q** ingedrukt. Je krijgt een wiel voor die tekst.

Dat is de modus **Quick**. In de modus **Manual**, in te stellen bij **How to pick** in de instellingen, druk je één keer op **Alt+Q** en klik je daarna.

Alle toetsen staan in de [gebruikershandleiding](../USER-GUIDE.md#keys).

## Slepen om te converteren

1. Begin een of meer bestanden te slepen in je bestandsbeheerder. Houd de muisknop ingedrukt.
2. Druk op **Alt+Q**. Het wiel laat zien wat deze bestanden kunnen worden.
3. Laat de muisknop los en kies een formaat. Beweeg op een Mac, en op Linux met Wayland, eerst de aanwijzer een beetje, zodat het wiel de bestanden ziet.

De nieuwe bestanden worden naast de originelen opgeslagen. De originelen worden niet gewijzigd en er wordt niets overschreven. Het werkt met afbeeldingen, PDF, video, audio, ondertitels, documenten, spreadsheets, data, archieven, e-books, lettertypen, 3D-modellen, kaarten, contacten en tekeningen. De [volledige lijst met formaten](../USER-GUIDE.md#what-it-converts) en de beperkingen staan in de gebruikershandleiding.

## Afbeeldingen vergroten

Op Windows, macOS en x64-Linux. Maak een afbeelding 2, 4, 8 of 16 keer zo breed en hoog met een AI-model dat op je pc draait. Download een model in de instellingen, pagina **Add-ons** (uitbreidingen), en kies **Upscale** (opschalen) op de pagina **Edit** (bewerken) van het converterwiel. Hiervoor is een grafische kaart met Vulkan nodig, en het resultaat is hoogstens 268 megapixel.

## Downloaden vanaf een link

Sleep een link en druk op **Alt+Q**: het wiel neemt hem aan. Bewaar de video als MP4, WEBM of MKV, in de kwaliteiten die de link heeft, of alleen het geluid als MP3, M4A of Opus, of de ondertitels. Dit gebruikt yt-dlp, dat je downloadt in de instellingen, pagina **Add-ons**. Download alleen waar je het recht toe hebt; veel sites verbieden het in hun voorwaarden.

## Instellingen

Open het menu van het pictogram in het systeemvak (op een Mac in de menubalk) en kies **Settings** (instellingen). Je sleept een tegel, zoals App, Website of Submenu, op het wiel of drukt op **Add item** (item toevoegen), sleept items om ze te verplaatsen en laat er een los op **Bin** (prullenbak) om het te verwijderen. Bestanden, programma's en weblinks kun je ook op het wiel slepen. Onder **Look** op de pagina **General** stel je lettertype, lettergrootte, wielgrootte, pictogramgrootte en lijndikte in. Je kunt ook de sneltoets wijzigen, **Start with Windows** (starten met Windows; op macOS en Linux **Start at login**) aanzetten en bepalen hoe geconverteerde bestanden worden opgeslagen. Wijzigingen worden vanzelf opgeslagen, en **Undo** (ongedaan maken) draait wijzigingen aan je wielen een voor een terug.

Op Windows krijgen bij de eerste start apps op het wiel met het standaardpictogram of een kale cirkel hun eigen pictogram. Een pictogram dat je zelf koos, wordt nooit vervangen.

## Documentatie

- [Gebruikershandleiding](../USER-GUIDE.md): alles wat je kunt doen.
- [Architectuur](../ARCHITECTURE.md): hoe Whirl is opgebouwd.
- [Ontwikkelen](../DEVELOPING.md): bouwen, testen en uitbrengen.
- [Changelog](../../CHANGELOG.md): wat elke versie bevat.

## Beveiliging en privacy

- Geen account en geen tracking. Whirl werkt zichzelf niet bij; de downloadtools hebben een knop **Update** (Bijwerken).
- Je bestanden worden op je eigen computer geconverteerd. Ze worden niet geüpload.
- Whirl gaat uit zichzelf voor één ding online: het pictogram van een website die je op het wiel hebt gezet, opgevraagd bij die website. Dat kun je in de instellingen uitzetten.
- Een add-on wordt alleen opgehaald als je op **Download** (Downloaden) of **Update** drukt. Een link wordt pas opgezocht nadat het wiel die heeft overgenomen.
- **Search** (Zoeken) bij geselecteerde tekst opent je browser op Google met die tekst.
- `config.json` bevat opdrachten die worden uitgevoerd zodra je ze kiest. Gebruik er geen van iemand die je niet vertrouwt.

Details en hoe je een probleem meldt staan in [SECURITY.md](../../SECURITY.md).

## Verwijderen

Voor macOS en Linux: zie de installatiepagina's hierboven. Op Windows:

1. Klik met de rechtermuisknop op het pictogram in het systeemvak en kies **Quit** (Afsluiten).
2. Open Windows **Instellingen**, daarna **Apps**, daarna **Geïnstalleerde apps**.
3. Zoek **Whirl** op en kies **Verwijderen**.

Je instellingen blijven bewaard. Om die ook te verwijderen, wis je de map `%APPDATA%\Whirl`.

## Meedoen

- Een bug, of iets wat Whirl zou moeten kunnen: [open een issue](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- Een beveiligingsprobleem: meld het privé, zoals in [SECURITY.md](../../SECURITY.md) staat.
- Code: lees [CONTRIBUTING.md](../../CONTRIBUTING.md). Iedereen houdt zich aan de [gedragscode](../../CODE_OF_CONDUCT.md).

## Steunen

Whirl is gratis. Als het nuttig voor je is en je dat met geld wilt laten blijken, kan dat op drie manieren:

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, wereldwijd.
- **[PayPal](https://paypal.me/AkshitBansal141)**, wereldwijd.
- **UPI**, vanuit elke UPI-app in India: `artistbansal2004@okaxis`

Een ster, een bugmelding of het aan iemand vertellen helpt net zo goed.

## Licentie

[MIT](../../LICENSE).

## Bronvermelding

- De pictogrammen komen uit de eigen pictogrambibliotheek van het project en vallen onder de MIT-licentie.
- De tekst van de website is gezet in [Geist en Geist Mono](https://github.com/vercel/geist-font), onder de SIL Open Font License 1.1 ([tekst](../../site/fonts/LICENSE-Geist.txt)).
- De converter gebruikt [FFmpeg](https://ffmpeg.org), ongewijzigd, onder de GNU Lesser General Public License, versie 2.1 of later. De broncode is [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz) en elke release bevat de broncode in `Whirl-<version>-media-sources.zip`.
- FFmpeg komt met andere bibliotheken, elk onder een eigen licentie.
- De add-ons maken geen deel uit van het installatiebestand; je downloadt ze in Instellingen. Het zijn yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), de modellen van Real-ESRGAN (BSD-3-Clause) en 4xHFA2k van Philip Hofmann (CC BY 4.0, omgezet naar ncnn).
- Op Linux wordt H.264-video gemaakt met de OpenH264-bibliotheek van Cisco, een add-on die je op de pagina **Add-ons** downloadt. OpenH264 Video Codec provided by Cisco Systems, Inc. Ze valt onder de BSD-licentie, met de H.264-patentlicentie van Cisco voor persoonlijk en onbetaald gebruik.
- Alle andere licenties staan in `THIRD-PARTY-NOTICES.txt`, dat met Whirl wordt meegeïnstalleerd. Het menu-item **Licences** (Licenties) in het systeemvak opent dit bestand.
- Whirl is geïnspireerd door Kando en Arc. Het is niet verbonden aan of goedgekeurd door hen, Microsoft of Apple. Windows is een handelsmerk van Microsoft, macOS van Apple, Linux van Linus Torvalds.
