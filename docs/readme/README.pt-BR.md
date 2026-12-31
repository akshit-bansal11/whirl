<!-- source: sha256:c6927e65d5cf -->
<h1 align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="../../assets/brand/whirl/whirl-wordmark-dark.svg"><img src="../../assets/brand/whirl/whirl-wordmark-light.svg" width="300" alt="Whirl"></picture></h1>

<p align="center">Um menu redondo para Windows que abre no ponteiro do mouse: abra aplicativos, execute comandos, aja sobre texto selecionado e converta arquivos.</p>

<p align="center">
<a href="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml"><img src="https://github.com/akshit-bansal11/whirl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases/latest"><img src="https://img.shields.io/github/v/release/akshit-bansal11/whirl" alt="Última versão"></a>
<a href="https://github.com/akshit-bansal11/whirl/releases"><img src="https://img.shields.io/github/downloads/akshit-bansal11/whirl/total" alt="Total de downloads"></a>
<a href="../../LICENSE"><img src="https://img.shields.io/github/license/akshit-bansal11/whirl" alt="Licença"></a>
<img src="https://img.shields.io/badge/platform-Windows%2010%20and%2011-informational" alt="Plataforma: Windows 10 e 11">
<a href="https://akshit-bansal11.github.io/whirl/"><img src="https://img.shields.io/badge/website-akshit--bansal11.github.io%2Fwhirl-black" alt="Site"></a>
</p>

<!-- languages:start -->
<p align="center"><a href="../../README.md">English</a> · <a href="README.ar.md">العربية</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.it.md">Italiano</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a></p>
<p align="center">Traduzido com ajuda de IA. O <a href="../../README.md">README em inglês</a> é o mais recente.</p>
<!-- languages:end -->

<p align="center"><img src="../../assets/wheel-full.png" width="520" alt="A roda do Whirl: de 1 a 10 itens que preenchem o círculo, para aplicativos, pastas, comandos e mais."></p>

## Por que Whirl

As coisas que você usa com frequência ficam a uma tecla e um movimento de distância, onde quer que o ponteiro esteja. Segure **Alt+Q**, aponte e solte. Os arquivos que você está arrastando podem ser mudados para outro formato na mesma roda, no seu próprio PC.

## Recursos

- Abra aplicativos, arquivos, pastas e sites, execute comandos e acione atalhos de teclado.
- Submenus: um item pode conter até outros 10, e cada um deles até 5 em um terceiro nível.
- Uma roda diferente para texto selecionado e uma para cada aplicativo que você escolher.
- Um conversor integrado: arraste arquivos para cima de um formato.
- Seus próprios ícones. Os aplicativos mostram o próprio ícone e os sites mostram o deles.
- Uma janela de configurações em que a própria roda é o editor.

<details>
<summary><b>Mais sobre os recursos</b></summary>

- Use com o mouse ou com o teclado. Digite para pesquisar.
- Até 8 rodas para o dia a dia, que você alterna com Page Up e Page Down, e até 32 rodas para aplicativos específicos. Uma roda para o VS Code já vem incluída.
- Ações difíceis de desfazer, como reiniciar, só são executadas enquanto você as mantém pressionadas.
- Segue os temas de contraste do Windows.
- Tem mais 143 ícones para escolher além do conjunto inicial.
- Seus próprios ícones podem vir de um arquivo SVG, de código SVG colado ou de uma imagem.
- Escrito em Rust. Desenha usando o próprio Windows, então não há nenhum motor web por dentro.

</details>

Medido nas máquinas Windows do GitHub no commit `02d6440`: instalador com 8.3 MB (8,330,304 bytes), instalado 29.8 MB (29,846,424 bytes), 5.2 MB de memória privada quando ocioso, a roda abre em 22.8 ms (mediana) e 24.2 ms (95 % das aberturas). No seu PC vai variar.

## Instalação

O Whirl precisa do Windows 10, versão 1607 ou posterior, ou do Windows 11, de 64 bits.

1. Baixe `Whirl-<version>-x64-setup.exe` na [página de versões](https://github.com/akshit-bansal11/whirl/releases/latest).
2. Execute o arquivo. O instalador não tem assinatura de código, então o Windows pode mostrar **O Windows protegeu o computador**. Isso significa que o Windows não conhece o fornecedor. Se você confia no arquivo, escolha **Mais informações** e depois **Executar assim mesmo**.

Ele instala apenas para o seu usuário e não pede permissão de administrador. Depois, o Whirl fica na bandeja do sistema, perto do relógio. Clique no ícone dele para abrir a roda ou clique com o botão direito para abrir o menu. Se uma versão mais antiga do Whirl estiver em execução, feche-a por esse menu antes de instalar.

Para conferir o arquivo antes, compare a impressão digital dele com a linha em `SHA256SUMS` da mesma versão:

```powershell
Get-FileHash .\Whirl-<version>-x64-setup.exe -Algorithm SHA256
```

Com a [CLI do GitHub](https://cli.github.com), você também pode verificar se o arquivo foi compilado por este repositório:

```powershell
gh attestation verify .\Whirl-<version>-x64-setup.exe --repo akshit-bansal11/whirl
```

## Início rápido

1. Segure **Alt+Q**. A roda abre no ponteiro.
2. Aponte para um espaço ou pressione as teclas de seta.
3. Solte para escolher. Um clique ou **Enter** também funciona. Espaços com submenu abrem um segundo anel.
4. Solte no centro, ou pressione **Escape**, para fechar a roda.
5. Selecione algum texto e segure **Alt+Q** novamente. Você ganha uma roda para esse texto.

Esse é o modo **Quick**. No modo **Manual**, escolhido em **How to pick** nas Configurações, você pressiona **Alt+Q** uma vez e depois clica.

Todas as teclas estão no [guia do usuário](../USER-GUIDE.md#keys).

## Arrastar para converter

1. Comece a arrastar um ou mais arquivos no Explorador de Arquivos. Mantenha o botão do mouse pressionado.
2. Pressione **Alt+Q**. A roda mostra em que esses arquivos podem ser convertidos.
3. A roda pega os arquivos na hora: solte o botão do mouse e escolha um formato.

Os novos arquivos são salvos ao lado dos originais. Os originais não são alterados e nada é sobrescrito. Funciona com imagens, PDF, vídeo, áudio, legendas, documentos, planilhas, dados, arquivos compactados, e-books, fontes, modelos 3D, mapas, contatos e desenhos. A [lista completa de formatos](../USER-GUIDE.md#what-it-converts) e os limites estão no guia do usuário.

## Ampliar imagens

Deixe uma imagem 2, 4, 8 ou 16 vezes mais larga e alta com um modelo de IA que roda no seu PC. Baixe um modelo nas Configurações, página **Add-ons** (Complementos), e depois escolha **Upscale** (Ampliar) na página **Tools** (Ferramentas) da roda do conversor. É preciso uma placa de vídeo com Vulkan, e o resultado tem no máximo 268 megapixels.

## Baixar de um link

Arraste um link e pressione **Alt+Q**: a roda o pega. Salve o vídeo como MP4, WEBM ou MKV, nas qualidades que o link oferece, ou só o som como MP3, M4A ou Opus, ou as legendas. Isso usa o yt-dlp, que você baixa nas Configurações, página **Add-ons**. Baixe apenas o que você tem direito de baixar; muitos sites proíbem isso em seus termos.

## Configurações

Clique com o botão direito no ícone da bandeja e escolha **Settings** (Configurações). Você arrasta um bloco, como aplicativo, site ou submenu, para um espaço da roda, arrasta espaços para movê-los e solta um no **Bin** (Lixeira) para removê-lo. Arquivos, programas e links da web também podem ser soltos em um espaço. Você também pode mudar o atalho, ativar **Start with Windows** (Iniciar com o Windows) e definir como os arquivos convertidos são salvos. As alterações são salvas sozinhas e **Undo** (Desfazer) desfaz as mudanças nas suas rodas uma de cada vez.

Na primeira vez que o Whirl é executado, os aplicativos da roda que têm o ícone padrão ou um círculo simples recebem o próprio ícone. Um ícone que você escolheu nunca é substituído.

## Documentação

- [Guia do usuário](../USER-GUIDE.md): tudo o que você pode fazer.
- [Arquitetura](../ARCHITECTURE.md): como o Whirl é construído.
- [Desenvolvimento](../DEVELOPING.md): compilar, testar e publicar versões.
- [Registro de alterações](../../CHANGELOG.md): o que cada versão traz.

## Segurança e privacidade

- Sem conta e sem rastreamento. O Whirl não se atualiza sozinho; as ferramentas de download têm um botão **Update** (Atualizar).
- Seus arquivos são convertidos e ampliados no seu PC. Eles não são enviados para lugar nenhum.
- O Whirl acessa a internet por conta própria por um único motivo: o ícone de um site que você colocou na roda, solicitado diretamente desse site. Você pode desligar isso.
- Um complemento só é obtido quando você pressiona **Download** (Baixar) ou **Update**. Um link só é consultado depois que a roda o pega.
- **Search** (Pesquisar) no texto selecionado abre o navegador no Google com esse texto.
- `config.json` contém comandos que são executados quando você os escolhe. Não use um arquivo de alguém em quem você não confia.

Detalhes e como relatar um problema estão em [SECURITY.md](../../SECURITY.md).

## Desinstalação

1. Clique com o botão direito no ícone da bandeja e escolha **Quit** (Sair).
2. Abra **Configurações** do Windows, depois **Aplicativos** e **Aplicativos instalados**.
3. Encontre o **Whirl** e escolha **Desinstalar**.

Suas configurações continuam salvas. Para removê-las também, exclua a pasta `%APPDATA%\Whirl`.

## Como contribuir

- Um erro ou algo que o Whirl deveria fazer: [abra uma issue](https://github.com/akshit-bansal11/whirl/issues/new/choose).
- Um problema de segurança: relate em privado, como diz [SECURITY.md](../../SECURITY.md).
- Código: leia [CONTRIBUTING.md](../../CONTRIBUTING.md). Todo mundo segue o [código de conduta](../../CODE_OF_CONDUCT.md).

## Apoio

O Whirl é gratuito. Se ele for útil para você e você quiser agradecer com dinheiro, há três formas:

- **[Ko-fi](https://ko-fi.com/akshit_bansal11)**, de qualquer lugar.
- **[PayPal](https://paypal.me/AkshitBansal141)**, de qualquer lugar.
- **UPI**, de qualquer aplicativo UPI na Índia: `artistbansal2004@okaxis`

Uma estrela, um relato de erro ou recomendar a alguém ajuda tanto quanto.

## Licença

[MIT](../../LICENSE).

## Créditos

- Ícones da biblioteca de ícones do projeto. Alguns foram redesenhados a partir do [Lucide](https://lucide.dev) (ISC), com partes vindas do [Feather](https://github.com/feathericons/feather) (MIT).
- O conversor usa [FFmpeg](https://ffmpeg.org), sem modificações, sob a GNU Lesser General Public License, versão 2.1 ou posterior. O código-fonte é [ffmpeg-9.1.tar.xz](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz), e cada versão traz o código-fonte em `Whirl-<version>-media-sources.zip`.
- O FFmpeg vem com LAME, libopus, libvorbis, libogg, libvpx, libwebp, dav1d, zlib e o runtime mingw-w64, cada um sob sua própria licença.
- Os complementos não fazem parte do instalador; você os baixa nas Configurações. Eles são yt-dlp (GPL-3.0-or-later), QuickJS-NG (MIT), Real-ESRGAN-ncnn-vulkan (MIT), os modelos Real-ESRGAN (BSD-3-Clause) e 4xHFA2k de Philip Hofmann (CC BY 4.0, convertido para ncnn).
- Todas as outras licenças estão em `THIRD-PARTY-NOTICES.txt`, que é instalado com o Whirl. O item **Licences** (Licenças) do menu da bandeja abre esse arquivo.
- O Whirl é inspirado no Kando e no Arc. Não é afiliado nem endossado por nenhum dos dois, nem pela Microsoft. Windows é uma marca registrada da Microsoft.
