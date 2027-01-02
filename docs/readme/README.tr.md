<!-- source: sha256:c39565116053 -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Windows, macOS ve Linux için fare imlecinde açılan yuvarlak bir menü: uygulama açın, komut çalıştırın, seçili metin üzerinde işlem yapın ve dosya dönüştürün.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Son sürüm"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Toplam indirme"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Lisans"></a>
<img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-informational" alt="Platformlar: Windows, macOS, Linux">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Web sitesi"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Yapay zeka yardımıyla çevrildi. En günceli <a href="../../README.md">İngilizce README</a> dosyasıdır.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="Whirl çarkı: uygulamalar, klasörler, komutlar ve daha fazlası için çemberi dolduran 1 ila 10 öğe."></p>

## Neden Whirl

Sık kullandıklarınız, imleç nerede olursa olsun bir tuş ve bir hareket uzağınızda. **Alt+Q** (Mac'te **Option+Q**) tuşlarını basılı tutun, gösterin ve bırakın. Sürüklediğiniz dosyalar aynı çarkta, kendi bilgisayarınızda başka bir biçime dönüştürülebilir.

## Özellikler

- Uygulama, dosya, klasör ve web sitesi açın, komut çalıştırın, kısayol tuşlarına bastırın.
- Bir çark 1 ile 10 arasında öğe alır ve öğeler daireyi doldurur. Bir öğe 10 öğeye kadar açabilir, bunların her biri de üçüncü düzeyde 5 öğeye kadar.
- 1'den 9'a kadar rakamlar ve 0 on yeri seçer.
- Yerleşik dönüştürücü: dosyaları bir biçimin üzerine sürükleyin.
- Seçili metin için ayrı bir çark ve seçtiğiniz her uygulama için bir çark.
- Üç çizgi kalınlığında simgeler, kendi simgeleriniz ve site simgeleri; Windows ve macOS'ta uygulama simgeleri de.
- Çarkın kendisinin düzenleyici olduğu bir ayarlar penceresi ve yazı tipi, boyutlar ve simge kalınlığı için **Look** (görünüm) grubu.

<details>
<summary><b>Özellikler hakkında daha fazlası</b></summary>

- Fare veya klavye ile kullanılır. Aramak için yazın.
- Page Up ve Page Down ile değiştirdiğiniz 8 günlük çarka kadar ve tek uygulamalar için 32 çarka kadar. Windows'ta VS Code için bir çark hazır gelir.
- Restart (yeniden başlatma) gibi geri alınması zor eylemler yalnızca basılı tuttuğunuz sürece çalışır.
- Kendi simgeleriniz bir SVG dosyasından, yapıştırılan SVG kodundan veya bir resimden gelebilir.
- Rust ile yazıldı. Çarkını kendisi çizer, yani içinde web motoru yoktur.

</details>

<p align="center"><img src="../../assets/editor.png" width="720" alt="Windows'taki ayarlar penceresi: çarkın kendisi düzenleyicidir."></p>

<p align="center"><img src="../../assets/look.png" width="390" alt="Windows'ta Look grubu: yazı tipi, yazı boyutu, çark boyutu, simge boyutu ve kalınlığıyla çark önizlemesi."> <img src="../../assets/converter.png" width="390" alt="Bir JPG resmi için dönüştürücü çarkı ve olası biçimler."></p>

GitHub'ın Windows makinelerinde `4739d12` commit'inde ölçüldü: yükleyici 8.5 MB (8,468,848 bayt), kurulu 30.3 MB (30,301,409 bayt), boştayken 5.1 MB özel bellek; çark 17.6 ms'de açılır (11 açılışın medyanı; başlangıçtan sonraki ilk açılış 85.5 ms sürdü). Sizin bilgisayarınızda farklı olur. macOS ve Linux için böyle ölçümler yok.

## Kurulum

macOS ve Linux sürümleri yalnızca otomatik testlerle denetlendi, gerçek bilgisayarlarda insanlar tarafından değil. Üç sistemde de aynı ayarlar penceresi vardır ve çarkın kendisi düzenleyicidir.

### Windows

Whirl, 64 bit Windows 10 (sürüm 1607 veya üzeri) ya da Windows 11 gerektirir.

1. [Sürümler sayfasından](https://github.com/akshit-bansal11/whirl/releases/latest) `Whirl-<version>-x64-setup.exe` dosyasını indirin.
2. Çalıştırın. Yükleyici kod imzalı değildir; bu yüzden Windows **Windows kişisel bilgisayarınızı korudu** uyarısını gösterebilir. Bu, Windows'un yayıncıyı tanımadığı anlamına gelir. Dosyaya güveniyorsanız **Ek bilgi** ve ardından **Yine de çalıştır** seçeneğini seçin.

Yalnızca kendi kullanıcınız için kurulur ve yönetici izni istemez. Ardından Whirl, saatin yanındaki sistem tepsisinde durur. Çarkı açmak için simgesine tıklayın veya menü için sağ tıklayın. Eski bir Whirl çalışıyorsa kurulumdan önce o menüden kapatın.

Dosyayı önce kontrol etmek isterseniz parmak izini aynı sürümdeki `SHA256SUMS` dosyasındaki satırla karşılaştırın:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

[GitHub CLI](https://cli.github.com) ile dosyanın bu depo tarafından derlendiğini de doğrulayabilirsiniz:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

### macOS

Whirl, Apple silicon veya Intel üzerinde macOS 11 veya üstünü gerektirir. [Sürümler sayfasından](https://github.com/akshit-bansal11/whirl/releases/latest) `Whirl-<version>-macos-universal.dmg` dosyasını indirin ve **Whirl**'ü **Uygulamalar**'a sürükleyin.

Whirl, Apple tarafından noter onaylı değildir; bu yüzden macOS onu hemen açmaz. Dosyaya güveniyorsanız:

1. Whirl'ü açmayı deneyin ve uyarıyı kapatın. Whirl'ü Çöp Sepeti'ne taşımayın.
2. **Sistem Ayarları**'nı, ardından **Gizlilik ve Güvenlik**'i açın.
3. Aşağı kaydırın, **Yine de Aç**'a, sonra **Aç**'a tıklayın.

Ayrıntılar: [macOS'a Whirl kurmak](../INSTALL-MACOS.md).

### Linux

x64 ve arm64 için `.deb`, `.rpm` ve `.tar.gz` dosyaları vardır. Whirl X11'de ve KDE Plasma, GNOME veya sway ile Wayland'de çalışır; Wayland'de bazı eylemler henüz çalışmaz. Bkz. [Linux'a Whirl kurmak](../INSTALL-LINUX.md).

## Hızlı başlangıç

1. **Alt+Q** tuşlarını basılı tutun. Çark işaretçinizin olduğu yerde açılır.
2. Bir öğeyi gösterin, ok tuşlarını kullanın veya numarasına basın (1–9, onuncusu için 0).
3. Seçmek için bırakın. Tıklama veya **Enter** de olur. Alt menüsü olan öğe ikinci bir halka açar.
4. Çarkı kapatmak için tuşları ortada bırakın veya **Escape** tuşuna basın.
5. Biraz metin seçip tekrar **Alt+Q** tuşlarını basılı tutun. O metin için bir çark açılır.

Bu **Quick** modudur. Ayarlardaki **How to pick** altından seçilen **Manual** modunda **Alt+Q** tuşlarına bir kez basar, sonra tıklarsınız.

Tüm tuşlar [kullanıcı kılavuzunda](../USER-GUIDE.md#keys) yer alır.

## Dönüştürmek için sürükleyin

1. Dosya yöneticinizde bir veya birkaç dosyayı sürüklemeye başlayın. Fare düğmesini basılı tutun.
2. **Alt+Q** tuşlarına basın. Çark, bu dosyaların hangi biçimlere dönüştürülebileceğini gösterir.
3. Fare düğmesini bırakıp bir biçim seçin. Mac'te ve Wayland kullanan Linux'ta çarkın dosyaları görmesi için önce imleci biraz oynatın.

Yeni dosyalar orijinallerin yanına kaydedilir. Orijinaller değiştirilmez ve hiçbir dosyanın üzerine yazılmaz. Görseller, PDF, video, ses, altyazı, belgeler, tablolar, veri, arşivler, e-kitaplar, yazı tipleri, 3D modeller, haritalar, kişiler ve çizimlerle çalışır. [Biçimlerin tam listesi](../USER-GUIDE.md#what-it-converts) ve sınırlamalar kullanıcı kılavuzundadır.

## Görselleri büyütme

Windows'ta, macOS'ta ve x64 Linux'ta. Bir resmi, bilgisayarınızda çalışan bir yapay zekâ modeliyle 2, 4, 8 veya 16 kat geniş ve yüksek yapın. Ayarlarda **Add-ons** (eklentiler) sayfasından bir model indirin, ardından dönüştürücü çarkının **Edit** (düzenle) sayfasında **Upscale** (büyüt) öğesini seçin. Vulkan destekli bir ekran kartı gerekir ve sonuç en fazla 268 megapiksel olur.

## Bağlantıdan indirme

Bir bağlantıyı sürükleyip **Alt+Q**'ya basın: çark onu alır. Videoyu, bağlantıda bulunan kalitelerde MP4, WEBM veya MKV olarak, yalnızca sesini MP3, M4A veya Opus olarak ya da altyazılarını kaydedin. Bunun için ayarların **Add-ons** sayfasından indirdiğiniz yt-dlp kullanılır. Yalnızca hakkınız olanı indirin; birçok site bunu koşullarında yasaklar.

## Ayarlar

Tepsi simgesinin (Mac'te menü çubuğu simgesinin) menüsünü açıp **Settings** (ayarlar) seçin. App, Website veya Submenu (alt menü) gibi bir karoyu çarkın üzerine sürükler ya da **Add item** (öğe ekle) düğmesine basarsınız; öğeleri taşımak için sürükler, kaldırmak için **Bin** (çöp kutusu) üzerine bırakırsınız. Dosyalar, programlar ve web bağlantıları da çarka bırakılabilir. **General** sayfasındaki **Look** altında yazı tipini, yazı boyutunu, çark boyutunu, simge boyutunu ve kalınlığını ayarlarsınız. Kısayolu değiştirebilir, **Start with Windows** (Windows ile başlat; macOS ve Linux'ta **Start at login**) seçeneğini açabilir ve dönüştürülen dosyaların nasıl kaydedileceğini belirleyebilirsiniz. Değişiklikler kendiliğinden kaydedilir ve **Undo** (geri al) çarklardaki değişiklikleri tek tek geri alır.

Windows'ta ilk çalıştırmada, çarkta standart simgesi veya düz dairesi olan uygulamalar kendi simgelerini alır. Sizin seçtiğiniz simge asla değiştirilmez.

## Belgeler

- [Kullanıcı kılavuzu](../USER-GUIDE.md): yapabileceğiniz her şey.
- [Mimari](../ARCHITECTURE.md): Whirl'ün nasıl oluşturulduğu.
- [Geliştirme](../DEVELOPING.md): derleme, test ve sürüm yayınlama.
- [Değişiklik günlüğü](../../CHANGELOG.md): her sürümde neler olduğu.

## Güvenlik ve gizlilik

- Hesap yok ve izleme yok. Whirl kendini güncellemez; indirme araçlarında bir **Update** (Güncelle) düğmesi vardır.
- Dosyalarınız kendi bilgisayarınızda dönüştürülür. Hiçbir yere yüklenmez.
- Whirl kendiliğinden yalnızca bir şey için çevrimiçi olur: çarka koyduğunuz bir sitenin simgesi, o siteden istenir. Bunu ayarlardan kapatabilirsiniz.
- Bir eklenti yalnızca **Download** (İndir) veya **Update** düğmesine bastığınızda alınır. Bir bağlantı yalnızca çark onu aldıktan sonra sorgulanır.
- Seçili metin üzerinde **Search** (Ara), o metinle tarayıcınızda Google'ı açar.
- `config.json`, seçtiğinizde çalışan komutlar içerir. Güvenmediğiniz birinden gelen dosyayı kullanmayın.

Ayrıntılar ve bir sorunu nasıl bildireceğiniz [SECURITY.md](../../SECURITY.md) dosyasındadır.

## Kaldırma

macOS ve Linux için yukarıdaki kurulum sayfalarına bakın. Windows'ta:

1. Sistem tepsisindeki simgeye sağ tıklayın ve **Quit** (Çıkış) seçeneğini seçin.
2. Windows **Ayarlar** uygulamasını açın, ardından **Uygulamalar**, sonra **Yüklü uygulamalar** bölümüne gidin.
3. **Whirl** uygulamasını bulun ve **Kaldır** seçeneğini seçin.

Ayarlarınız kalır. Onları da kaldırmak için `%APPDATA%\Whirl` klasörünü silin.

## Katkıda bulunma

- Bir hata ya da Whirl'ün yapması gereken bir şey: [bir sorun bildirin](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- Bir güvenlik sorunu: [SECURITY.md](../../SECURITY.md) dosyasında anlatıldığı gibi özel olarak bildirin.
- Kod: [CONTRIBUTING.md](../../CONTRIBUTING.md) dosyasını okuyun. Herkes [davranış kurallarına](../../CODE_OF_CONDUCT.md) uyar.

## Destek

Whirl ücretsizdir. İşinize yarıyorsa ve bunu maddi olarak göstermek isterseniz üç yol var:

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, her yerden.
- **[PayPal](https://paypal.me/AkshitBansal141)**, her yerden.
- **UPI**, Hindistan'daki herhangi bir UPI uygulamasından: `artistbansal2004@okaxis`

Bir yıldız vermek, bir hata bildirmek veya başkalarına anlatmak da aynı ölçüde yardımcı olur.

## Lisans

[MIT](../../LICENSE).

## Teşekkürler

- Simgeler projenin kendi simge kitaplığındandır ve MIT lisanslıdır.
- Web sitesinin metni SIL Open Font License 1.1 ([metin](../../site/fonts/LICENSE-Geist.txt)) altındaki [Geist ve Geist Mono](https://github.com/vercel/geist-font) ile dizilmiştir.
- Dönüştürücü, değiştirilmemiş [FFmpeg](https://ffmpeg.org) yazılımını GNU Lesser General Public License, sürüm 2.1 veya sonrası altında kullanır. Kaynak kodu [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz) dosyasındadır ve her sürümde kaynaklar `Whirl-<version>-media-sources.zip` içinde yer alır.
- FFmpeg, her biri kendi lisansına sahip başka kitaplıklarla gelir.
- Eklentiler yükleyicinin parçası değildir; onları Ayarlar'dan indirirsiniz. Bunlar yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), Real-ESRGAN modelleri (BSD-3-Clause) ve Philip Hofmann'dan 4xHFA2k (CC BY 4.0, ncnn biçimine dönüştürülmüş) şeklindedir.
- Linux'ta H.264 video, **Add-ons** sayfasından indirdiğiniz bir eklenti olan Cisco'nun OpenH264 kitaplığıyla oluşturulur. OpenH264 Video Codec provided by Cisco Systems, Inc. BSD lisansı altındadır; kişisel ve ücretsiz kullanım için Cisco'nun H.264 patent lisansı da geçerlidir.
- Diğer tüm lisanslar Whirl ile birlikte kurulan `THIRD-PARTY-NOTICES.txt` dosyasındadır. Sistem tepsisi menüsündeki **Licences** (Lisanslar) öğesi bu dosyayı açar.
- Whirl, Kando ve Arc'tan esinlenmiştir. Onlarla, Microsoft veya Apple ile bağlantılı değildir ve onlarca desteklenmez. Windows Microsoft'un, macOS Apple'ın, Linux Linus Torvalds'ın ticari markasıdır.
