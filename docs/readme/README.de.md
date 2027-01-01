<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Ein rundes Menü für Windows, das sich am Mauszeiger öffnet: Apps öffnen, Befehle ausführen, markierten Text bearbeiten und Dateien umwandeln.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Aktuelle Version"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Downloads gesamt"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Lizenz"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="Plattform: Windows 10 und 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Website"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Mit KI-Hilfe übersetzt. Die <a href="../../README.md">englische README</a> ist die aktuellste.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Das Whirl-Rad: 1 bis 10 Einträge, die den Kreis füllen, für Apps, Ordner, Befehle und mehr."></p>

## Warum Whirl

Die Dinge, die du oft brauchst, sind nur einen Tastendruck und eine Mausbewegung entfernt – egal, wo dein Zeiger gerade ist. Halte **Alt+Q** gedrückt, zeige darauf und lass los. Dateien, die du gerade ziehst, lassen sich auf demselben Rad direkt auf deinem eigenen PC in ein anderes Format umwandeln.

## Funktionen

- Apps, Dateien, Ordner und Websites öffnen, Befehle ausführen und Tastenkombinationen senden.
- Untermenüs: Ein Eintrag kann bis zu 10 weitere enthalten, und jeder davon bis zu 5 auf einer dritten Ebene.
- Ein eigenes Rad für markierten Text und eines für jede App, die du auswählst.
- Eingebauter Konverter: Ziehe Dateien einfach auf ein Format.
- Eigene Symbole. Apps zeigen ihr eigenes Symbol und Websites ihres.
- Ein Einstellungsfenster, in dem das Rad selbst der Editor ist.

<details>
<summary><b>Mehr zu den Funktionen</b></summary>

- Mit Maus oder Tastatur bedienbar. Tippe zum Suchen.
- Bis zu 8 Alltagsräder, zwischen denen du mit Page Up und Page Down wechselst, und bis zu 32 Räder für einzelne Apps. Ein Rad für VS Code ist bereits enthalten.
- Aktionen, die sich schwer rückgängig machen lassen, wie Restart (Neustart), laufen nur, während du sie gedrückt hältst.
- Folgt den Kontrastdesigns von Windows.
- Zusätzlich zum ersten Satz gibt es 143 weitere Symbole zur Auswahl.
- Eigene Symbole können aus einer SVG-Datei, aus eingefügtem SVG-Code oder aus einem Bild stammen.
- In Rust geschrieben. Whirl zeichnet direkt mit Windows, es steckt also keine Web-Engine darin.

</details>

Gemessen auf GitHubs Windows-Rechnern bei Commit `02d6440`: Installationsprogramm 8.3 MB (8,330,304 Bytes), installiert 29.8 MB (29,846,424 Bytes), 5.2 MB privater Arbeitsspeicher im Leerlauf; das Rad öffnet sich in 22.8 ms (Median) und 24.2 ms (95 % der Öffnungen). Auf deinem PC können die Werte anders ausfallen.

## Installation

Whirl braucht 64-Bit-Windows 10 ab Version 1607 oder Windows 11.

1. Lade `Whirl-<version>-x64-setup.exe` von der [Releases-Seite](https://github.com/akshit-bansal11/whirl/releases/latest) herunter.
2. Starte die Datei. Das Installationsprogramm ist nicht digital signiert, daher zeigt Windows möglicherweise **Der Computer wurde durch Windows geschützt** an. Das bedeutet, dass Windows den Herausgeber nicht kennt. Wenn du der Datei vertraust, wähle **Weitere Informationen** und dann **Trotzdem ausführen**.

Es wird nur für dein Benutzerkonto installiert und fragt nicht nach Administratorrechten. Whirl liegt danach im Infobereich neben der Uhr. Klicke auf das Symbol, um das Rad zu öffnen, oder klicke mit der rechten Maustaste für das Menü. Falls bereits eine ältere Version von Whirl läuft, beende sie vor der Installation über dieses Menü.

Wenn du die Datei vorher prüfen willst, vergleiche ihren Fingerabdruck mit der Zeile in `SHA256SUMS` desselben Releases:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

Mit der [GitHub CLI](https://cli.github.com) kannst du außerdem prüfen, ob die Datei von diesem Repository erstellt wurde:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

## Schnellstart

1. Halte **Alt+Q** gedrückt. Das Rad öffnet sich an deinem Mauszeiger.
2. Zeige auf einen Platz oder nutze die Pfeiltasten.
3. Lass los, um ihn auszuwählen. Ein Klick oder **Enter** geht auch. Plätze mit einem Untermenü öffnen einen zweiten Ring.
4. Lass in der Mitte los oder drücke **Escape**, um das Rad zu schließen.
5. Markiere etwas Text und halte wieder **Alt+Q** gedrückt. Du bekommst ein Rad für diesen Text.

Das ist der Modus **Quick**. Im Modus **Manual**, einstellbar unter **How to pick** in den Einstellungen, drückst du **Alt+Q** einmal und klickst dann.

Alle Tasten stehen im [Benutzerhandbuch](../USER-GUIDE.md#keys).

## Ziehen zum Umwandeln

1. Beginne, eine oder mehrere Dateien im Datei-Explorer zu ziehen. Lass die Maustaste gedrückt.
2. Drücke **Alt+Q**. Das Rad zeigt, in welche Formate sich die Dateien umwandeln lassen.
3. Das Rad nimmt die Dateien sofort: Lass die Maustaste los und wähle ein Format.

Die neuen Dateien werden neben den Originalen gespeichert. Die Originale bleiben unverändert und nichts wird überschrieben. Das funktioniert mit Bildern, PDF, Video, Audio, Untertiteln, Dokumenten, Tabellen, Daten, Archiven, E-Books, Schriftarten, 3D-Modellen, Karten, Kontakten und Zeichnungen. Die [vollständige Formatliste](../USER-GUIDE.md#what-it-converts) und die Einschränkungen findest du im Benutzerhandbuch.

## Bilder hochskalieren

Mach ein Bild mit einem KI-Modell, das auf deinem PC läuft, 2-, 4-, 8- oder 16-mal so breit und hoch. Lade ein Modell in den Einstellungen auf der Seite **Add-ons** (Erweiterungen) herunter und wähle dann **Upscale** (Hochskalieren) auf der Seite **Tools** (Werkzeuge) des Konverter-Rads. Dafür wird eine Grafikkarte mit Vulkan gebraucht, und das Ergebnis hat höchstens 268 Megapixel.

## Aus einem Link herunterladen

Ziehe einen Link und drücke **Alt+Q**: Das Rad nimmt ihn an. Speichere das Video als MP4, WEBM oder MKV in den Qualitäten, die der Link bietet, oder nur den Ton als MP3, M4A oder Opus, oder die Untertitel. Das nutzt yt-dlp, das du in den Einstellungen auf der Seite **Add-ons** herunterlädst. Lade nur herunter, wozu du das Recht hast; viele Websites verbieten es in ihren Nutzungsbedingungen.

## Einstellungen

Klicke mit der rechten Maustaste auf das Symbol im Infobereich und wähle **Settings** (Einstellungen). Du ziehst eine Kachel wie App, Website oder Submenu (Untermenü) auf einen Platz auf dem Rad, ziehst Plätze zum Verschieben umher und lässt einen Platz auf **Bin** (Papierkorb) los, um ihn zu entfernen. Dateien, Programme und Weblinks lassen sich ebenfalls auf einen Platz ziehen. Du kannst auch die Tastenkombination ändern, **Start with Windows** (Mit Windows starten) einschalten und festlegen, wie umgewandelte Dateien gespeichert werden. Änderungen werden automatisch gespeichert, und **Undo** (Rückgängig) nimmt Änderungen an deinen Rädern Schritt für Schritt zurück.

Beim ersten Start von Whirl bekommen Apps auf dem Rad, die das Standardsymbol oder einen schlichten Kreis haben, ihr eigenes Symbol. Ein Symbol, das du selbst gewählt hast, wird nie ersetzt.

## Dokumentation

- [Benutzerhandbuch](../USER-GUIDE.md): alles, was du machen kannst.
- [Architektur](../ARCHITECTURE.md): wie Whirl aufgebaut ist.
- [Entwicklung](../DEVELOPING.md): bauen, testen und veröffentlichen.
- [Änderungsprotokoll](../../CHANGELOG.md): was in jeder Version steckt.

## Sicherheit und Datenschutz

- Kein Konto und kein Tracking. Whirl aktualisiert sich nicht selbst; die Download-Werkzeuge haben eine Schaltfläche **Update** (Aktualisieren).
- Deine Dateien werden auf deinem PC umgewandelt und hochskaliert. Sie werden nicht hochgeladen.
- Whirl geht von sich aus nur für eine einzige Sache online: um das Symbol einer Website, die du auf das Rad gelegt hast, von dieser Website abzurufen. Das kannst du abschalten.
- Eine Erweiterung wird erst abgerufen, wenn du auf **Download** (Herunterladen) oder **Update** drückst. Ein Link wird erst nachgeschlagen, nachdem das Rad ihn angenommen hat.
- **Search** (Suchen) auf markiertem Text öffnet deinen Browser mit diesem Text bei Google.
- `config.json` enthält Befehle, die ausgeführt werden, wenn du sie auswählst. Verwende keine Datei von jemandem, dem du nicht vertraust.

Einzelheiten und wie du ein Problem meldest, findest du in [SECURITY.md](../../SECURITY.md).

## Deinstallieren

1. Klicke mit der rechten Maustaste auf das Symbol im Infobereich und wähle **Quit** (Beenden).
2. Öffne die Windows-**Einstellungen**, dann **Apps** und dann **Installierte Apps**.
3. Suche **Whirl** und wähle **Deinstallieren**.

Deine Einstellungen bleiben erhalten. Wenn du sie auch entfernen willst, lösche den Ordner `%APPDATA%\Whirl`.

## Mitmachen

- Ein Fehler oder etwas, das Whirl können sollte: [öffne ein Issue](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- Ein Sicherheitsproblem: melde es vertraulich, wie in [SECURITY.md](../../SECURITY.md) beschrieben.
- Code: lies [CONTRIBUTING.md](../../CONTRIBUTING.md). Alle halten sich an den [Verhaltenskodex](../../CODE_OF_CONDUCT.md).

## Unterstützen

Whirl ist kostenlos. Wenn es dir hilft und du das finanziell zeigen möchtest, gibt es drei Möglichkeiten:

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, von überall aus.
- **[PayPal](https://paypal.me/AkshitBansal141)**, von überall aus.
- **UPI**, über jede UPI-App in Indien: `artistbansal2004@okaxis`

Ein Stern, ein Fehlerbericht oder eine Weiterempfehlung hilft genauso sehr.

## Lizenz

[MIT](../../LICENSE).

## Danksagungen

- Symbole aus der Symbolbibliothek des Projekts. Einige sind nach [Lucide](https://lucide.dev) (ISC) neu gezeichnet; Teile davon stammen von [Feather](https://github.com/feathericons/feather) (MIT).
- Der Konverter nutzt [FFmpeg](https://ffmpeg.org) unverändert unter der GNU Lesser General Public License, Version 2.1 oder neuer. Der Quellcode liegt unter [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), und jedes Release enthält die Quellen in `Whirl-<version>-media-sources.zip`.
- FFmpeg bringt LAME, libopus, libvorbis, libogg, libvpx, libwebp, dav1d, zlib und die mingw-w64-Laufzeitbibliothek mit, jeweils unter eigener Lizenz.
- Die Erweiterungen sind nicht Teil des Installationsprogramms; du lädst sie in den Einstellungen herunter. Es sind yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), die Real-ESRGAN-Modelle (BSD-3-Clause) und 4xHFA2k von Philip Hofmann (CC BY 4.0, in ncnn umgewandelt).
- Alle weiteren Lizenzen stehen in `THIRD-PARTY-NOTICES.txt`, die zusammen mit Whirl installiert wird. Der Menüeintrag **Licences** (Lizenzen) im Infobereich öffnet die Datei.
- Whirl ist von Kando und Arc inspiriert. Es steht in keiner Verbindung zu einem der beiden oder zu Microsoft und wird von keinem von ihnen unterstützt. Windows ist eine Marke von Microsoft.
