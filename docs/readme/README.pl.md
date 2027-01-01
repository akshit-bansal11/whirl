<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Okrągłe menu dla systemu Windows, które otwiera się przy kursorze myszy: otwieraj aplikacje, uruchamiaj polecenia, działaj na zaznaczonym tekście i konwertuj pliki.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Najnowsze wydanie"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Łączna liczba pobrań"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licencja"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="Platforma: Windows 10 i 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Strona internetowa"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Przetłumaczono z pomocą AI. Najnowszy jest <a href="../../README.md">angielski plik README</a>.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Koło Whirl: od 1 do 10 pozycji wypełniających okrąg, na aplikacje, foldery, polecenia i nie tylko."></p>

## Dlaczego Whirl

Dzieli Cię od rzeczy, których używasz często, tylko jedno naciśnięcie klawisza i jeden ruch myszy, niezależnie od tego, gdzie jest kursor. Przytrzymaj **Alt+Q**, wskaż i puść. Przeciągane pliki możesz zmienić na inny format na tym samym kole, na własnym komputerze.

## Funkcje

- Otwieraj aplikacje, pliki, foldery i strony internetowe, uruchamiaj polecenia i naciskaj skróty klawiszowe.
- Podmenu: pozycja może pomieścić do 10 kolejnych, a każda z nich do 5 na trzecim poziomie.
- Osobne koło dla zaznaczonego tekstu i po jednym dla każdej wybranej aplikacji.
- Wbudowany konwerter: przeciągnij pliki na wybrany format.
- Własne ikony. Aplikacje pokazują swoją ikonę, a strony internetowe swoją.
- Okno ustawień, w którym samo koło jest edytorem.

<details>
<summary><b>Więcej o funkcjach</b></summary>

- Korzystaj myszą albo klawiaturą. Pisz, aby wyszukiwać.
- Do 8 codziennych kół, między którymi przełączasz się klawiszami Page Up i Page Down, oraz do 32 kół dla pojedynczych aplikacji. Koło dla VS Code jest już dołączone.
- Akcje trudne do cofnięcia, takie jak Restart (Uruchom ponownie), uruchamiają się tylko wtedy, gdy je przytrzymasz.
- Dostosowuje się do motywów kontrastu systemu Windows.
- Ma 143 dodatkowe ikony do wyboru oprócz podstawowego zestawu.
- Własne ikony mogą pochodzić z pliku SVG, z wklejonego kodu SVG albo z obrazka.
- Napisany w języku Rust. Rysuje bezpośrednio przez system Windows, więc nie zawiera silnika przeglądarki.

</details>

Zmierzono na maszynach Windows w serwisie GitHub przy commicie `02d6440`: instalator 8.3 MB (8,330,304 bajty), po instalacji 29.8 MB (29,846,424 bajty), 5.2 MB pamięci prywatnej w spoczynku, koło otwiera się w 22.8 ms (mediana) i 24.2 ms (95 % otwarć). Na Twoim komputerze wyniki będą inne.

## Instalacja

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

## Szybki start

1. Przytrzymaj **Alt+Q**. Koło otworzy się przy kursorze.
2. Wskaż miejsce kursorem albo użyj klawiszy strzałek.
3. Puść klawisze, aby je wybrać. Działa też kliknięcie lub **Enter**. Miejsca z podmenu otwierają drugi pierścień.
4. Puść klawisze na środku albo naciśnij **Escape**, aby zamknąć koło.
5. Zaznacz jakiś tekst i znów przytrzymaj **Alt+Q**. Zobaczysz koło dla tego tekstu.

To tryb **Quick**. W trybie **Manual**, wybieranym w **How to pick** w ustawieniach, naciskasz **Alt+Q** raz, a potem klikasz.

Wszystkie klawisze znajdziesz w [podręczniku użytkownika](../USER-GUIDE.md#keys).

## Przeciągnij, aby przekonwertować

1. Zacznij przeciągać jeden lub więcej plików w Eksploratorze plików. Trzymaj wciśnięty przycisk myszy.
2. Naciśnij **Alt+Q**. Koło pokaże, na co można zamienić te pliki.
3. Koło od razu przejmuje pliki: puść przycisk myszy i wybierz format.

Nowe pliki zapisują się obok oryginałów. Oryginały nie są zmieniane i nic nie jest nadpisywane. Działa z obrazkami, PDF, wideo, audio, napisami, dokumentami, arkuszami, danymi, archiwami, e-bookami, czcionkami, modelami 3D, mapami, kontaktami i rysunkami. [Pełna lista formatów](../USER-GUIDE.md#what-it-converts) i ograniczenia są w podręczniku użytkownika.

## Powiększaj obrazy

Powiększ obraz 2, 4, 8 lub 16 razy na szerokość i wysokość za pomocą modelu AI działającego na Twoim komputerze. Pobierz model w Ustawieniach, na stronie **Add-ons** (Dodatki), a potem wybierz **Upscale** (Powiększ) na stronie **Tools** (Narzędzia) koła konwertera. Wymaga karty graficznej z obsługą Vulkan, a wynik ma co najwyżej 268 megapikseli.

## Pobieraj z linku

Przeciągnij link i naciśnij **Alt+Q**: koło go przejmie. Zapisz wideo jako MP4, WEBM lub MKV, w jakościach dostępnych w linku, albo tylko jego dźwięk jako MP3, M4A lub Opus, albo jego napisy. Wykorzystuje do tego yt-dlp, który pobierasz w Ustawieniach, na stronie **Add-ons**. Pobieraj tylko to, do czego masz prawo; wiele stron zabrania tego w swoim regulaminie.

## Ustawienia

Kliknij prawym przyciskiem myszy ikonę w zasobniku i wybierz **Settings** (Ustawienia). Przeciągasz kafelek, na przykład App (aplikacja), Website (strona internetowa) lub Submenu (podmenu), na wybrane miejsce na kole, przeciągasz miejsca, aby je przenieść, a upuszczając pozycję na **Bin** (Kosz), usuwasz ją. Na miejsce na kole możesz też upuszczać pliki, programy i linki internetowe. Możesz również zmienić skrót klawiszowy, włączyć **Start with Windows** (Uruchamiaj z systemem Windows) i ustawić sposób zapisywania przekonwertowanych plików. Zmiany zapisują się same, a **Undo** (Cofnij) cofa zmiany w kołach po jednej na raz.

Przy pierwszym uruchomieniu Whirl aplikacje na kole, które mają standardową ikonę albo zwykłe kółko, otrzymują własną ikonę. Ikona wybrana przez Ciebie nigdy nie jest zastępowana.

## Dokumentacja

- [Podręcznik użytkownika](../USER-GUIDE.md): wszystko, co możesz zrobić.
- [Architektura](../ARCHITECTURE.md): jak zbudowano Whirl.
- [Rozwój](../DEVELOPING.md): budowanie, testowanie i wydawanie.
- [Lista zmian](../../CHANGELOG.md): co zawiera każda wersja.

## Bezpieczeństwo i prywatność

- Bez konta i bez śledzenia. Whirl sam się nie aktualizuje; narzędzia do pobierania mają przycisk **Update** (Aktualizuj).
- Twoje pliki są konwertowane i powiększane na Twoim komputerze. Nie są nigdzie wysyłane.
- Whirl sam łączy się z internetem tylko w jednym celu: aby pobrać ikonę strony internetowej dodanej do koła, bezpośrednio z tej strony. Możesz to wyłączyć.
- Dodatek jest pobierany dopiero wtedy, gdy naciśniesz **Download** (Pobierz) lub **Update**. Link jest sprawdzany dopiero po przejęciu go przez koło.
- **Search** (Szukaj) na zaznaczonym tekście otwiera przeglądarkę na Google z tym tekstem.
- `config.json` zawiera polecenia, które uruchamiają się po ich wybraniu. Nie używaj tego pliku od osoby, której nie ufasz.

Szczegóły i sposób zgłaszania problemów znajdziesz w [SECURITY.md](../../SECURITY.md).

## Odinstalowywanie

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

- Ikony z biblioteki ikon projektu. Część przerysowano z [Lucide](https://lucide.dev) (ISC), którego fragmenty pochodzą z [Feather](https://github.com/feathericons/feather) (MIT).
- Konwerter używa niezmodyfikowanego [FFmpeg](https://ffmpeg.org) na licencji GNU Lesser General Public License, wersja 2.1 lub nowsza. Jego kod źródłowy to [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), a każde wydanie zawiera źródła w pliku `Whirl-<version>-media-sources.zip`.
- FFmpeg zawiera biblioteki LAME, libopus, libvorbis, libogg, libvpx, libwebp, dav1d, zlib oraz środowisko uruchomieniowe mingw-w64, każdą na własnej licencji.
- Dodatki nie są częścią instalatora; pobierasz je w Ustawieniach. Są to yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), modele Real-ESRGAN (BSD-3-Clause) oraz 4xHFA2k, którego autorem jest Philip Hofmann (CC BY 4.0, przekonwertowany do ncnn).
- Wszystkie pozostałe licencje znajdują się w pliku `THIRD-PARTY-NOTICES.txt`, który instaluje się razem z Whirl. Otwiera go pozycja **Licences** (Licencje) w menu zasobnika.
- Whirl jest inspirowany programami Kando i Arc. Nie jest powiązany z żadnym z nich ani z firmą Microsoft, ani nie jest przez nie wspierany. Windows jest znakiem towarowym firmy Microsoft.
