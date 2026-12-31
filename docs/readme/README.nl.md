<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Een rond menu voor Windows dat bij je muisaanwijzer opent: open apps, voer opdrachten uit, werk met geselecteerde tekst en converteer bestanden.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Nieuwste release"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Totaal aantal downloads"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licentie"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="Platform: Windows 10 en 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Website"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Vertaald met behulp van AI. De <a href="../../README.md">Engelse README</a> is de nieuwste versie.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Het Whirl-wiel: 1 tot 10 items die de cirkel vullen, voor apps, mappen, opdrachten en meer."></p>

## Waarom Whirl

De dingen die je vaak gebruikt zijn één toetsaanslag en één beweging weg, waar je muisaanwijzer ook staat. Houd **Alt+Q** ingedrukt, wijs en laat los. Bestanden die je sleept kun je op hetzelfde wiel omzetten naar een ander formaat, gewoon op je eigen pc.

## Functies

- Open apps, bestanden, mappen en websites, voer opdrachten uit en stuur sneltoetsen.
- Submenu's: een item kan tot 10 extra items bevatten, en elk daarvan tot 5 op een derde niveau.
- Een apart wiel voor geselecteerde tekst, en één voor elke app die je kiest.
- Een ingebouwde converter: sleep bestanden naar een formaat.
- Je eigen pictogrammen. Apps tonen hun eigen pictogram en websites tonen dat van hen.
- Een instellingenvenster waarin het wiel zelf de editor is.

<details>
<summary><b>Meer over de functies</b></summary>

- Gebruik het met de muis of het toetsenbord. Typ om te zoeken.
- Tot 8 wielen voor dagelijks gebruik, waartussen je wisselt met Page Up en Page Down, en tot 32 wielen voor losse apps. Een wiel voor VS Code is inbegrepen.
- Acties die moeilijk terug te draaien zijn, zoals Restart (opnieuw opstarten), worden alleen uitgevoerd zolang je ze ingedrukt houdt.
- Volgt de contrastthema's van Windows.
- Heeft naast de eerste set nog 143 extra pictogrammen om uit te kiezen.
- Je eigen pictogrammen kunnen uit een SVG-bestand, geplakte SVG-code of een afbeelding komen.
- Geschreven in Rust. Het tekent met Windows zelf, dus er zit geen webengine in.

</details>

Gemeten op de Windows-machines van GitHub bij commit `02d6440`: installatiebestand 8.3 MB (8,330,304 bytes), geïnstalleerd 29.8 MB (29,846,424 bytes), 5.2 MB privé-geheugen in rust, en het wiel opent in 22.8 ms (mediaan) en 24.2 ms (95 % van de gevallen). Op jouw pc kan dit afwijken.

## Installeren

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

## Snel starten

1. Houd **Alt+Q** ingedrukt. Het wiel opent bij je muisaanwijzer.
2. Wijs naar een plek of gebruik de pijltjestoetsen.
3. Laat los om die te kiezen. Klikken of **Enter** kan ook. Plekken met een submenu openen een tweede ring.
4. Laat in het midden los, of druk op **Escape**, om het wiel te sluiten.
5. Selecteer wat tekst en houd opnieuw **Alt+Q** ingedrukt. Je krijgt een wiel voor die tekst.

Dat is de modus **Quick**. In de modus **Manual**, in te stellen bij **How to pick** in de instellingen, druk je één keer op **Alt+Q** en klik je daarna.

Alle toetsen staan in de [gebruikershandleiding](../USER-GUIDE.md#keys).

## Slepen om te converteren

1. Begin één of meer bestanden te slepen in Verkenner. Houd de muisknop ingedrukt.
2. Druk op **Alt+Q**. Het wiel laat zien wat deze bestanden kunnen worden.
3. Het wiel neemt de bestanden meteen over: laat de muisknop los en kies een formaat.

De nieuwe bestanden worden naast de originelen opgeslagen. De originelen worden niet gewijzigd en er wordt niets overschreven. Het werkt met afbeeldingen, PDF, video, audio, ondertitels, documenten, spreadsheets, data, archieven, e-books, lettertypen, 3D-modellen, kaarten, contacten en tekeningen. De [volledige lijst met formaten](../USER-GUIDE.md#what-it-converts) en de beperkingen staan in de gebruikershandleiding.

## Afbeeldingen vergroten

Maak een afbeelding 2, 4, 8 of 16 keer zo breed en hoog met een AI-model dat op je pc draait. Download een model in Instellingen, op de pagina **Add-ons**, en kies daarna **Upscale** (Vergroten) op de pagina **Tools** (Hulpmiddelen) van het converteerwiel. Hiervoor is een grafische kaart met Vulkan nodig, en het resultaat heeft maximaal 268 megapixel.

## Downloaden vanaf een link

Sleep een link en druk op **Alt+Q**: het wiel neemt hem over. Sla de video op als MP4, WEBM of MKV, in de kwaliteiten die de link heeft, of alleen het geluid als MP3, M4A of Opus, of de ondertitels. Dit gebruikt yt-dlp, dat je downloadt in Instellingen, op de pagina **Add-ons**. Download alleen waar je recht op hebt; veel sites verbieden dit in hun voorwaarden.

## Instellingen

Klik met de rechtermuisknop op het pictogram in het systeemvak en kies **Settings** (Instellingen). Je sleept een tegel, zoals App, Website of Submenu, naar een plek op het wiel, sleept plekken om ze te verplaatsen en laat er één los op **Bin** (Prullenbak) om die te verwijderen. Bestanden, programma's en weblinks kunnen ook naar een plek worden gesleept. Je kunt ook de sneltoets aanpassen, **Start with Windows** (Starten met Windows) aanzetten en instellen hoe geconverteerde bestanden worden opgeslagen. Wijzigingen worden automatisch opgeslagen en met **Undo** (Ongedaan maken) draai je wijzigingen aan je wielen één voor één terug.

De eerste keer dat Whirl start, krijgen apps op het wiel die het standaardpictogram of een simpele cirkel hebben hun eigen pictogram. Een pictogram dat je zelf hebt gekozen wordt nooit vervangen.

## Documentatie

- [Gebruikershandleiding](../USER-GUIDE.md): alles wat je kunt doen.
- [Architectuur](../ARCHITECTURE.md): hoe Whirl is opgebouwd.
- [Ontwikkelen](../DEVELOPING.md): bouwen, testen en uitbrengen.
- [Changelog](../../CHANGELOG.md): wat elke versie bevat.

## Beveiliging en privacy

- Geen account en geen tracking. Whirl werkt zichzelf niet bij; de downloadtools hebben een knop **Update** (Bijwerken).
- Je bestanden worden op je pc geconverteerd en vergroot. Ze worden niet geüpload.
- Whirl gaat maar voor één ding uit zichzelf het internet op: het pictogram van een website die je op het wiel zet, opgevraagd bij die website. Je kunt dit uitzetten.
- Een add-on wordt alleen opgehaald als je op **Download** (Downloaden) of **Update** drukt. Een link wordt pas opgezocht nadat het wiel die heeft overgenomen.
- **Search** (Zoeken) bij geselecteerde tekst opent je browser op Google met die tekst.
- `config.json` bevat opdrachten die worden uitgevoerd zodra je ze kiest. Gebruik er geen van iemand die je niet vertrouwt.

Details en hoe je een probleem meldt staan in [SECURITY.md](../../SECURITY.md).

## Verwijderen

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

- Pictogrammen uit de pictogrammenbibliotheek van het project. Sommige zijn opnieuw getekend naar [Lucide](https://lucide.dev) (ISC), waarvan delen uit [Feather](https://github.com/feathericons/feather) (MIT) komen.
- De converter gebruikt [FFmpeg](https://ffmpeg.org), ongewijzigd, onder de GNU Lesser General Public License, versie 2.1 of later. De broncode is [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz) en elke release bevat de broncode in `Whirl-<version>-media-sources.zip`.
- FFmpeg wordt geleverd met LAME, libopus, libvorbis, libogg, libvpx, libwebp, dav1d, zlib en de mingw-w64-runtime, elk onder de eigen licentie.
- De add-ons maken geen deel uit van het installatiebestand; je downloadt ze in Instellingen. Het zijn yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), de modellen van Real-ESRGAN (BSD-3-Clause) en 4xHFA2k van Philip Hofmann (CC BY 4.0, omgezet naar ncnn).
- Alle andere licenties staan in `THIRD-PARTY-NOTICES.txt`, dat met Whirl wordt meegeïnstalleerd. Het menu-item **Licences** (Licenties) in het systeemvak opent dit bestand.
- Whirl is geïnspireerd op Kando en Arc. Het is niet verbonden met of goedgekeurd door een van beide, of door Microsoft. Windows is een handelsmerk van Microsoft.
