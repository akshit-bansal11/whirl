<!-- source: sha256:c39565116053 -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Okrągłe menu dla Windows, macOS i Linuksa, które otwiera się przy wskaźniku myszy: uruchamiaj aplikacje i polecenia, działaj na zaznaczonym tekście i konwertuj pliki.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Najnowsze wydanie"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Łączna liczba pobrań"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licencja"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="Platformy: Windows, macOS, Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Strona internetowa"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Przetłumaczono z pomocą AI. Najnowszy jest <a href="../../README.md">angielski plik README</a>.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Koło Whirl: od 1 do 10 pozycji wypełniających okrąg, na aplikacje, foldery, polecenia i nie tylko."></p>

## Dlaczego Whirl

To, czego często używasz, jest o jedno naciśnięcie i jeden ruch, gdziekolwiek jest wskaźnik. Przytrzymaj **Alt+Q** (na Macu **Option+Q**), wskaż i puść. Przeciągane pliki możesz na tym samym kole zmienić w inny format, na własnym komputerze.

## Funkcje

- Otwieraj aplikacje, pliki, foldery i strony, uruchamiaj polecenia i naciskaj skróty.
- Koło mieści od 1 do 10 pozycji, które wypełniają okrąg. Pozycja może otwierać do 10 kolejnych, a każda z nich do 5 na trzecim poziomie.
- Cyfry od 1 do 9 oraz 0 wybierają dziesięć miejsc.
- Wbudowany konwerter: przeciągnij pliki na format.
- Osobne koło dla zaznaczonego tekstu i po jednym dla każdej wybranej aplikacji.
- Ikony w trzech grubościach linii, własne ikony oraz ikony stron; w Windows i macOS także ikony aplikacji.
- Okno ustawień, w którym samo koło jest edytorem, oraz grupa **Look** (wygląd) z czcionką, rozmiarami i grubością ikon.

<details>
<summary><b>Więcej o funkcjach</b></summary>

- Obsługa myszą lub klawiaturą. Pisz, aby szukać.
- Do 8 codziennych kół, przełączanych klawiszami Page Up i Page Down, i do 32 kół dla pojedynczych aplikacji. W Windows dołączone jest koło dla VS Code.
- Działania trudne do cofnięcia, takie jak Restart (ponowne uruchomienie), działają tylko, gdy je przytrzymujesz.
- Własne ikony mogą pochodzić z pliku SVG, wklejonego kodu SVG lub obrazu.
- Napisany w Rust. Sam rysuje swoje koło, więc nie ma w nim silnika przeglądarki.

</details>

<p align="center"><img src="../../assets/editor.png" width="720" alt="Okno ustawień w Windows: samo koło jest edytorem."></p>

<p align="center"><img src="../../assets/look.png" width="390" alt="Grupa Look w Windows: podgląd koła z czcionką, rozmiarem tekstu, koła i ikon oraz grubością linii."> <img src="../../assets/converter.png" width="390" alt="Koło konwertera dla obrazu JPG z możliwymi formatami."></p>

Zmierzone na maszynach Windows w GitHub przy commicie `4739d12`: instalator 8.5 MB (8,468,848 bajtów), po instalacji 30.3 MB (30,301,409 bajtów), 5.1 MB pamięci prywatnej w spoczynku, koło otwiera się w 17.6 ms (mediana z 11 otwarć; pierwsze po starcie trwało 85.5 ms). Na Twoim komputerze będzie inaczej. Dla macOS i Linuksa nie ma takich danych.

## Instalacja

Wersje dla macOS i Linuksa sprawdzono tylko testami automatycznymi, nie przez ludzi na prawdziwych komputerach. Wszystkie trzy systemy mają to samo okno ustawień, w którym samo koło jest edytorem.

### Windows

Whirl wymaga 64-bitowego systemu Windows 10 w wersji 1607 lub nowszej albo Windows 11.

1. Pobierz `Whirl-<version>-x64-setup.exe` ze [strony wydań](https://github.com/akshit-bansal11/whirl/releases/latest).
2. Uruchom go. Instalator nie jest podpisany cyfrowo, więc Windows może pokazać komunikat **System Windows ochronił ten komputer**. Oznacza to, że Windows nie zna wydawcy. Jeśli ufasz temu plikowi, wybierz **Więcej informacji**, a potem **Uruchom mimo to**.

Program instaluje się tylko dla Twojego użytkownika i nie wymaga uprawnień administratora. Następnie Whirl siedzi w zasobniku systemowym obok zegara. Kliknij jego ikonę, aby otworzyć koło, albo kliknij prawym przyciskiem myszy, aby otworzyć menu. Jeśli działa starsza wersja Whirl, zamknij ją z tego menu przed instalacją.

Aby najpierw sprawdzić plik, porównaj jego sumę kontrolną z wierszem w pliku `SHA256SUMS` z tego samego wydania:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

Za pomocą [GitHub CLI](https://cli.github.com) możesz też sprawdzić, czy plik został zbudowany z tego repozytorium:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

### macOS

Whirl wymaga macOS 11 lub nowszego, na Apple silicon lub Intel. Pobierz `Whirl-<version>-macos-universal.dmg` ze [strony wydań](https://github.com/akshit-bansal11/whirl/releases/latest) i przeciągnij **Whirl** do **Aplikacji**.

Apple nie notaryzowało Whirl, więc macOS nie otworzy go od razu. Jeśli ufasz plikowi:

1. Spróbuj otworzyć Whirl i zamknij ostrzeżenie. Nie przenoś Whirl do Kosza.
2. Otwórz **Ustawienia systemowe**, potem **Prywatność i ochrona**.
3. Przewiń w dół, kliknij **Otwórz mimo to**, a potem **Otwórz**.

Więcej w [Instalacja Whirl na macOS](../INSTALL-MACOS.md).

### Linux

Są pliki `.deb`, `.rpm` i `.tar.gz` dla x64 i arm64. Whirl działa na X11 oraz na Wayland z KDE Plasma, GNOME lub sway, gdzie niektóre działania jeszcze nie działają. Zobacz [Instalacja Whirl na Linuksie](../INSTALL-LINUX.md).

## Szybki start

1. Przytrzymaj **Alt+Q**. Koło otworzy się przy kursorze.
2. Wskaż pozycję, użyj strzałek albo naciśnij jej numer (od 1 do 9, a 0 dla dziesiątej).
3. Puść, aby ją wybrać. Działa też kliknięcie lub **Enter**. Pozycja z podmenu otwiera drugi pierścień.
4. Puść klawisze na środku albo naciśnij **Escape**, aby zamknąć koło.
5. Zaznacz jakiś tekst i znów przytrzymaj **Alt+Q**. Zobaczysz koło dla tego tekstu.

To tryb **Quick**. W trybie **Manual**, wybieranym w **How to pick** w ustawieniach, naciskasz **Alt+Q** raz, a potem klikasz.

Wszystkie klawisze znajdziesz w [podręczniku użytkownika](../USER-GUIDE.md#keys).

## Przeciągnij, aby przekonwertować

1. Zacznij przeciągać jeden lub więcej plików w menedżerze plików. Trzymaj przycisk myszy.
2. Naciśnij **Alt+Q**. Koło pokaże, na co można zamienić te pliki.
3. Puść przycisk myszy i wybierz format. Na Macu oraz w Linuksie z Wayland najpierw lekko porusz wskaźnikiem, aby koło zobaczyło pliki.

Nowe pliki zapisują się obok oryginałów. Oryginały nie są zmieniane i nic nie jest nadpisywane. Działa z obrazkami, PDF, wideo, audio, napisami, dokumentami, arkuszami, danymi, archiwami, e-bookami, czcionkami, modelami 3D, mapami, kontaktami i rysunkami. [Pełna lista formatów](../USER-GUIDE.md#what-it-converts) i ograniczenia są w podręczniku użytkownika.

## Powiększaj obrazy

W Windows, macOS i w Linuksie x64. Powiększ obraz 2, 4, 8 lub 16 razy na szerokość i wysokość modelem AI działającym na Twoim komputerze. Pobierz model w ustawieniach, na stronie **Add-ons** (dodatki), a potem wybierz **Upscale** (powiększ) na stronie **Edit** (edycja) koła konwertera. Potrzebna jest karta graficzna z Vulkan, a wynik ma najwyżej 268 megapikseli.

## Pobieraj z linku

Przeciągnij link i naciśnij **Alt+Q**: koło go przyjmie. Zapisz film jako MP4, WEBM lub MKV w jakościach dostępnych w linku, albo sam dźwięk jako MP3, M4A lub Opus, albo napisy. Używa to yt-dlp, które pobierasz w ustawieniach, na stronie **Add-ons**. Pobieraj tylko to, do czego masz prawo; wiele serwisów zabrania tego w regulaminie.

## Ustawienia

Otwórz menu ikony w zasobniku (na Macu na pasku menu) i wybierz **Settings** (ustawienia). Przeciągasz kafelek, taki jak App, Website lub Submenu (podmenu), na koło albo naciskasz **Add item** (dodaj pozycję), przeciągasz pozycje, aby je przenieść, i upuszczasz jedną na **Bin** (kosz), aby ją usunąć. Na koło możesz też upuszczać pliki, programy i linki. W **Look** na stronie **General** ustawiasz czcionkę, rozmiar tekstu, koła i ikon oraz grubość linii. Możesz też zmienić skrót, włączyć **Start with Windows** (uruchamiaj z Windows; w macOS i Linuksie **Start at login**) i wybrać sposób zapisu przekonwertowanych plików. Zmiany zapisują się same, a **Undo** (cofnij) cofa zmiany w kołach po jednej.

W Windows przy pierwszym uruchomieniu aplikacje na kole, które mają ikonę standardową lub zwykłe kółko, dostają własną ikonę. Ikona wybrana przez Ciebie nigdy nie jest zastępowana.

## Dokumentacja

- [Podręcznik użytkownika](../USER-GUIDE.md): wszystko, co możesz zrobić.
- [Architektura](../ARCHITECTURE.md): jak zbudowano Whirl.
- [Rozwój](../DEVELOPING.md): budowanie, testowanie i wydawanie.
- [Lista zmian](../../CHANGELOG.md): co zawiera każda wersja.

## Bezpieczeństwo i prywatność

- Bez konta i bez śledzenia. Whirl sam się nie aktualizuje; narzędzia do pobierania mają przycisk **Update** (Aktualizuj).
- Pliki są konwertowane na Twoim komputerze. Nie są nigdzie wysyłane.
- Whirl sam łączy się z siecią tylko w jednym celu: po ikonę strony, którą dodasz do koła, pobieraną z tej strony. Możesz to wyłączyć w ustawieniach.
- Dodatek jest pobierany dopiero wtedy, gdy naciśniesz **Download** (Pobierz) lub **Update**. Link jest sprawdzany dopiero po przejęciu go przez koło.
- **Search** (Szukaj) na zaznaczonym tekście otwiera przeglądarkę na Google z tym tekstem.
- `config.json` zawiera polecenia, które uruchamiają się po ich wybraniu. Nie używaj tego pliku od osoby, której nie ufasz.

Szczegóły i sposób zgłaszania problemów znajdziesz w [SECURITY.md](../../SECURITY.md).

## Odinstalowywanie

Dla macOS i Linuksa zobacz strony instalacji powyżej. W Windows:

1. Kliknij prawym przyciskiem myszy ikonę w zasobniku i wybierz **Quit** (Zakończ).
2. Otwórz **Ustawienia** systemu Windows, potem **Aplikacje**, potem **Zainstalowane aplikacje**.
3. Znajdź **Whirl** i wybierz **Odinstaluj**.

Twoje ustawienia zostaną zachowane. Aby usunąć je również, usuń folder `%APPDATA%\Whirl`.

## Współtworzenie

- Błąd albo pomysł na nową funkcję Whirl: [otwórz zgłoszenie](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- Problem z bezpieczeństwem: zgłoś go prywatnie zgodnie z [SECURITY.md](../../SECURITY.md).
- Kod: przeczytaj [CONTRIBUTING.md](../../CONTRIBUTING.md). Wszystkich obowiązuje [kodeks postępowania](../../CODE_OF_CONDUCT.md).

## Wsparcie

Whirl jest darmowy. Jeśli Ci się przydaje i chcesz się za to odwdzięczyć finansowo, są trzy sposoby:

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, z dowolnego miejsca.
- **[PayPal](https://paypal.me/AkshitBansal141)**, z dowolnego miejsca.
- **UPI**, z dowolnej aplikacji UPI w Indiach: `artistbansal2004@okaxis`

Gwiazdka, zgłoszenie błędu albo polecenie programu komuś innemu pomagają tak samo.

## Licencja

[MIT](../../LICENSE).

## Podziękowania

- Ikony pochodzą z własnej biblioteki ikon projektu, na licencji MIT.
- Tekst na stronie jest złożony krojem [Geist i Geist Mono](https://github.com/vercel/geist-font) na licencji SIL Open Font License 1.1 ([treść](../../site/fonts/LICENSE-Geist.txt)).
- Konwerter używa niezmodyfikowanego [FFmpeg](https://ffmpeg.org) na licencji GNU Lesser General Public License, wersja 2.1 lub nowsza. Jego kod źródłowy to [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), a każde wydanie zawiera źródła w pliku `Whirl-<version>-media-sources.zip`.
- FFmpeg zawiera inne biblioteki, każdą na własnej licencji.
- Dodatki nie są częścią instalatora; pobierasz je w Ustawieniach. Są to yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), modele Real-ESRGAN (BSD-3-Clause) oraz 4xHFA2k, którego autorem jest Philip Hofmann (CC BY 4.0, przekonwertowany do ncnn).
- W systemie Linux wideo H.264 powstaje za pomocą biblioteki OpenH264 firmy Cisco, dodatku pobieranego na stronie **Add-ons**. OpenH264 Video Codec provided by Cisco Systems, Inc. Jest ona na licencji BSD, z licencją patentową Cisco na H.264 do użytku osobistego i niezarobkowego.
- Wszystkie pozostałe licencje znajdują się w pliku `THIRD-PARTY-NOTICES.txt`, który instaluje się razem z Whirl. Otwiera go pozycja **Licences** (Licencje) w menu zasobnika.
- Whirl jest inspirowany Kando i Arc. Nie jest z nimi, z Microsoft ani z Apple związany ani przez nich popierany. Windows to znak towarowy Microsoft, macOS firmy Apple, a Linux Linusa Torvaldsa.
