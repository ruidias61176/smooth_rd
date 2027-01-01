# Changes

What is under a version here becomes the text of its release, and what the program shows before it updates. So it is written for
those who use Smooth: what they will notice, in plain words.

## 0.6.8

### Novo

- **Aplicações abertas dentro dos grupos**: no fim da ilha das aplicações, depois de uma linha fina, aparecem só as que estão abertas e vivem dentro de um grupo. Sem nenhuma aberta, não ocupa espaço.
- **Número de janelas** no ícone, quando uma aplicação tem mais do que uma. Também dentro dos grupos.
- **Separadores dos browsers**: por baixo de cada janela aparece a lista dos separadores dela, e um clique vai direto ao que queres. Se o browser não os mostrar, ficam só as janelas.
- **Dispositivos Bluetooth a carregar**: um raio verde junto à bateria, e um aviso aos 100%. Ratos e teclados Logitech dizem-no eles próprios; nos que não sabem dizer, o Smooth percebe pela percentagem a subir, e por isso demora mais.

### Melhorado

- Um clique numa aplicação com **várias janelas** abre a lista para escolheres, em vez de adivinhar. Com uma só, vai direto a ela, como antes. Com o teclado, continua a passar de janela em janela.
- A lista das janelas diz qual está à frente e quais estão minimizadas.

Cada uma destas novidades pode ser desligada em Definições → Barra → Aplicações, menos a dos dispositivos.

## 0.6.7

### Novo

- **Baterias** dos auscultadores, do rato e do teclado Bluetooth: na ilha do topo, e junto ao relógio quando alguma está fraca. Há aviso aos 20, 10 e 5%. No portátil, também o do próprio computador e do carregador.
- **Claude Code**: um aviso quando termina ou precisa de uma resposta, e um clique leva à janela dele. Liga-se em Definições → Avisos.
- **Nota rápida**: uma folha que se grava sozinha, no widget e na ilha do topo. Na pesquisa, `nota comprar pão` acrescenta uma linha.
- **Espaços de trabalho**: arruma as janelas, dá-lhes um nome e um clique volta a abri-las e a pô-las no lugar, com os ficheiros, as pastas e as páginas que tinham. Na ilha “Espaços de trabalho” (Definições → Barra) ou na pesquisa.
- **Números e progresso nos ícones** da barra: mensagens por ler, e uma linha que cresce com uma cópia. Vem do Smooth 0.7, de fursonek.
- **Letras das músicas** na ilha do topo, linha a linha. Vêm desligadas: Definições → Barra → Letra da música. Usa um ficheiro .lrc ao lado da música ou o lrclib.net, que recebe o título e o artista. Também vem do Smooth 0.7.
- O relógio do Ambiente de Trabalho mostra a **meteorologia** por baixo da data; um clique abre a previsão. Pode ser desligada nas Definições.
- Os próximos eventos têm o título **AGENDA**, como as tarefas.

### Corrigido

- Na ilha do topo, o botão **Abrir o leitor** aparece mesmo quando o leitor está escondido, de lado ou junto ao relógio, e chama-o.
- No álbum aparece só o ano, e não a data toda.

## 0.6.6

### Novo

- **Alt+Tab em Flip 3D e Cover Flow**: uma pilha de janelas em profundidade, ou a escolhida ao meio e as outras viradas de lado. Definições → Atalhos → Estilo do Alt+Tab. A grelha continua a ser a habitual.
- **Ilhas unidas**: junta duas ou mais ilhas num só fundo e poupa espaço. Definições → Barra → Ilhas unidas. Em ecrãs pequenos, quando falta espaço, unem-se sozinhas em vez de desaparecerem.
- **Mais sobre a música**, na ilha do topo: um clique na capa ou no título mostra o álbum, a faixa, o género, o formato e o ficheiro, com botões para abrir o leitor e a pasta.

### Corrigido

- A **capa do álbum** do AIMP passa a aparecer: o Smooth volta a pedi-la quando ainda não está pronta e, se não vier, vai buscá-la ao ficheiro ou à pasta.
- A **cor de destaque automática** muda quando mudas o fundo do ecrã, seja qual for a forma de o mudar.
- O relógio do Ambiente de Trabalho já pode ser arrastado para **qualquer ecrã**.

### Melhorado

- No explorador, a coluna que mostra o ficheiro é mais larga e **ajustável**: arrasta a margem esquerda dela. A largura fica guardada, e um duplo clique repõe a habitual. As etiquetas dos dados já não aparecem cortadas.
- No tabuleiro da ilha do topo, os nomes dos ficheiros aparecem em duas linhas.
- O anel das transferências tem a cor de destaque do Smooth, com brilho.

O Flip 3D e o Cover Flow vêm do “Windows All-in-One Utility”, de rafatahmed210907 (GPL-3.0), baseado no Smooth.

## 0.6.5

### Novo

- **Ilha do topo**: fica escondida e desce no cimo do ecrã quando começa uma música, quando chega uma notificação, ou quando paras o rato a meio da margem de cima. Aí tens o leitor de música e o **tabuleiro de ficheiros**: arrastas ficheiros para lá e vais buscá-los mais tarde, um a um ou todos de uma vez. Os ficheiros não saem de onde estão. A música e as notificações deixam de aparecer na ilha do meio. Tudo se liga e desliga em Definições → Barra.
- No explorador, o painel da direita mostra **mais dados do ficheiro**: título, autor, páginas, dimensões, câmara, duração, versão, data de criação e proprietário, conforme o tipo. Há também um botão **Propriedades**, que abre as do Windows.

### Corrigido

- O anel à volta do browser reconhece o **Comet** e o **Opera Air**.

### Créditos

- A forma de a ilha do topo dar pelo rato sem estorvar os separadores do browser: ideia do "Windows All-in-One Utility" de rafatahmed210907 (GPL-3.0).

## 0.6.4

### Novo

- **Transferências** na barra: uma ilha que só aparece enquanto o browser transfere um ficheiro para a pasta Transferências, com um anel que se vai enchendo, a percentagem e o tempo que falta. No fim mostra o nome durante dois minutos: um clique abre o ficheiro, ou mostra-o na pasta se for um programa. Desliga-se em Definições → Barra.
- **Anel à volta do browser**: enquanto transfere um ficheiro, o ícone dele na barra tem um anel verde que se vai enchendo. Se o browser estiver num grupo, o anel fica à volta do grupo.
- **Copiar o texto de uma captura**: um botão novo na captura e nas imagens copiadas. O texto é lido pelo Windows, no teu PC.
- **Abrir com uma aplicação da barra**: larga um ficheiro em cima do ícone dela. Entre os ícones continua a ser afixado.
- **Procurar nas Definições**: um campo no topo mostra as opções de todas as páginas.

### Créditos

- Ler texto de imagens, abrir ficheiros com uma aplicação, procurar nas definições e saber quando uma transferência acaba: adaptado do Smooth 0.7.
- Saber o tamanho de uma transferência e os anéis que se enchem: do "Windows All-in-One Utility" de rafatahmed210907 (GPL-3.0).

## 0.6.3

### Novo

- **Cópia de segurança**: em Definições → Geral podes exportar tudo para um único ficheiro (definições, barra, grupos, nomes, ícones, tarefas, eventos e o que o explorador guarda) e importá-lo noutro PC. Se a Dropbox, o Ambiente de Trabalho ou a tua pasta de utilizador estiverem noutro sítio, os caminhos são acertados. A importação pode ser anulada. O ficheiro inclui os endereços dos teus calendários, por isso não o partilhes.
- Podes mudar a **saudação** ("Bom dia, Rui") em Definições → Geral: uma para cada parte do dia ou sempre a mesma, com ou sem o teu nome.
- Quando arrastas um ícone para um **grupo** da barra, aparece o nome do grupo. O mesmo acontece ao levares ficheiros para a Reciclagem ou para uma pasta com links escolhidos.

## 0.6.2

### Novo

- **Mudar o nome** do que está nas ilhas, com o botão direito, também dentro dos grupos e das pastas com links escolhidos. O ficheiro ou a
  aplicação ficam com o nome que tinham. Se deixares o nome vazio, volta ao original.
- **Ícones das pastas guardados no Smooth**: no Explorador do Smooth, botão direito numa pasta → "Mudar ícone…". Fica no explorador e na
  barra, e a Dropbox já não o apaga, como faz com os que são postos pelo Windows nas pastas partilhadas.
- **Reorganizar os ícones dentro dos grupos**: abre o grupo e arrasta-os. Os primeiros quatro são os que se veem no botão.

## 0.6.1

### Corrigido

- O ícone da Reciclagem muda quando fica vazia ou cheia. Restos de um Windows antigo num disco faziam-na parecer sempre cheia.
- No Explorador do Smooth, cada pasta aparece com o mesmo ícone em todo o lado, e um ícone que mudes aparece quando voltas à janela. As
  pastas fixas têm lá o ícone que têm na barra. As pastas amarelas do Windows e da Dropbox seguem o aspeto das outras.
- A janela do Explorador do Smooth fica no botão dele na barra, e não num botão à parte.
- No Explorador do Smooth, as colunas e o caminho começam na pasta em que entras, como o Ambiente de Trabalho ou as Transferências, e não
  no disco. A seta para cima continua a levar-te à pasta acima.

### Melhor

- Podes mudar o ícone do **botão Iniciar** em Definições → Barra: espiral, quadrados, pontos ou uma imagem tua. Os três primeiros seguem a
  cor de destaque.
- No Ambiente de Trabalho, as tarefas têm título, separado do relógio, com um "+" para acrescentar mais.

## 0.6.0

### Novo

- **Explorador do Smooth**: uma janela própria para as tuas pastas, em vez da do Windows. Abre por colunas, com pré-visualização de imagens,
  PDF e texto, separadores, favoritos, cores nas pastas e pesquisa nas subpastas. As
  pastas com ícone próprio aparecem com ele. Está na barra e abre também quando carregas numa pasta
  fixa. O Explorador do Windows continua lá: desligas isto em Definições → Barra → As pastas abrem no Smooth.
- **Duas pastas** lado a lado, para copiar e mover de uma para a outra, com progresso, cancelar e anular (Ctrl+Z). Eliminar vai para a
  Reciclagem. É o Windows que faz o trabalho e que pergunta antes de substituir alguma coisa.
- **Pastas que mostram só o que escolhes.** Com o botão direito numa pasta fixa, "Escolher o que mostra": o ícone passa a abrir um painel com
  esses links e um botão para a pasta inteira. Larga ficheiros ou pastas em cima do ícone para acrescentar mais. Nada é copiado nem movido.
- **Reciclagem** na ilha dos ficheiros. O ícone muda quando está cheia, e podes escolher os dois. Larga ficheiros em cima para os eliminar;
  o botão direito permite esvaziá-la.
- **No Ambiente de Trabalho**: relógio, data, próximos eventos e tarefas, atrás das janelas. Liga-se em Definições → No Ambiente de Trabalho,
  onde escolhes o que mostra, o tamanho, a cor e o tipo de letra. Arrasta-o para onde quiseres.
- As tarefas têm **prioridade**, na bandeira de cada uma ou escrevendo !, !! ou !!!, e ordenam-se por prioridade, por data ou como foram
  escritas.

### Melhor

- Os atalhos que pões na barra ficam guardados no Smooth, e podes apagar os originais do Ambiente de Trabalho. Ficheiros e pastas
  continuam no seu lugar e não são copiados.
- O que já não existe aparece com um sinal de aviso, em vez de uma letra. Se voltar ao lugar, o ícone também volta.

## 0.5.6

### Novo

- Uma ilha só para ficheiros e pastas, separada das aplicações. Liga-se em Definições → Barra → Ficheiros, e o que já estava fixo passa
  para lá. Arrasta ficheiros do Explorador para a ilha, ou ícones e grupos de uma ilha para a outra.

## 0.5.5

### Novo

- Nos avisos dos eventos podes adiar 5 minutos ou dispensar de vez. A contagem do evento na pílula também se pode dispensar, e desaparece
  sozinha depois de carregares em "Entrar".

### Melhor

- O aviso antes dos eventos chama a atenção: a pílula fica amarela e preta, como um sinal de perigo, e aumenta e diminui até passares o
  rato por ela. O primeiro aviso também dura 1 minuto.
- Os grupos da barra têm um fundo mais sólido, que se mantém quando o ícone cresce.

## 0.5.4

### Novo

- Grupos de aplicações na barra. Segura um ícone por cima de outro até este se iluminar e larga: ficam num só botão, que abre um painel com
  todas. Podes dar-lhe nome e ícone, e retirar aplicações ou desagrupar com o botão direito.
- Ficheiros e pastas na barra. Arrasta-os do Explorador para as aplicações e ficam lá fixos.
- Aviso 10 e 2 minutos antes de cada evento dos calendários, na pílula. Desliga-se em Definições → Avisos → Antes dos eventos.
- Botão "Entrar" nos eventos com um link do Zoom, Teams, Meet, Webex, Whereby ou Jitsi, no aviso e no calendário. Nos eventos do Moodle, o
  botão "Abrir" leva à página do evento ou ao calendário desse dia.
- A dois minutos do início, o evento com link aparece na pílula mesmo com música a tocar.

### Melhor

- As cores da barra ganham contraste quando o vidro é claro.
- A espiral do botão Iniciar tem menos voltas e linhas mais grossas, para se ver melhor.

## 0.5.3

### Corrigido

- O botão Iniciar da barra também mostra a espiral, na cor de destaque.

## 0.5.2

### Novo

- O Smooth tem um símbolo novo, uma espiral quadrada. Dentro do Smooth, segue a cor de destaque escolhida em Definições → Aspeto.

### Melhor

- Em instalações novas, o nome das capturas de ecrã começa por "PS.". Quem já usa o Smooth pode mudá-lo em Definições → Capturas de
  ecrã.

## 0.5.1

A primeira versão deste fork.

### Novo

- O Smooth está em português de Portugal.
- Capturas de ecrã: Print Screen para todos os ecrãs e Ctrl+4 para uma área. Ficam no ambiente de trabalho.
- A música do AIMP aparece na pílula.
- As definições mostram o estado de cada calendário.

### Corrigido

- Um clique numa aplicação escondida junto ao relógio traz a janela de volta, em vez de abrir a aplicação outra vez.
- A caixa de ícones da barra do Windows já não fica aberta quando o Smooth arranca.
- Os programas em segundo plano sem nome aparecem com o nome da aplicação.
- Os programas desinstalados deixam de ficar fixos na barra.

## 0.5.0

### New

- Icons of programs in the background can be pinned to the bar. Choose "Pin icons" in quick settings, or go to Settings → Bar → Tray
  icons.
- With a bar on every screen, each can show only the apps that have a window there. It is "Open apps" under Settings → Bar.
- Panels can float beside the bar, so nothing on it moves when they open. Turn on "Floating panels" under Settings → Bar.
- The preview of a player has buttons for previous, pause and next, and they reach that player and no other.
- The volume of each app is one click away: the arrow next to the volume in quick settings.
- The size of the app icons on the bar can be chosen, from 16 to 32 pixels.
- A middle click can close an app instead of opening a new window. There is a switch for it under Settings → Bar.
- The disk island can show how busy the disk is instead of the free space.
- The accent can be the one of Windows. That also follows programs with moving wallpapers when they set it.
- The brightness of a screen that shows HDR can be changed.

### Better

- Search finds files on all disks when Windows is set to index them.
- New programs show up in Start within seconds, and uninstalled ones leave it.
- A click on a notification opens what it is about when the program says where that is.
- The bar steps aside for more games, not only those from Steam.
- Another tab or another page of the settings changes only what is new, and the rest no longer blinks. Changing a colour or a size no
  longer takes you back to the top of the page.
- Icons in the notification area are sharp.
- A picture of the wallpaper stands in for the glass on Windows 10, and the icons there are no longer empty boxes. Smooth is still made
  for Windows 11.

### Fixed

- SourceTree and other programs that show their progress on the taskbar no longer crash at their start.
- Menus of icons in the background stay open, and the bar no longer covers their last entries.
- Pinned profiles of Chrome and Brave have their own icon, open, and keep their windows to themselves.
- The bar comes back over maximized windows that draw their own title bar.
- Programs that dim the screen or draw on it no longer make the bar go away.
- Alt+Tab goes to the previous window even when the pointer lies over another one.
- Turning off the bar on other screens no longer crashes Smooth when the settings are open on one of them.
- A laptop beside a bigger screen has its brightness back, and a screen that cannot be dimmed no longer dims another one.
- Events made in other time zones show at the right time. Events on weekdays stay away from the weekend, and those that give their length
  have one.
- "timer 1.5h" runs for an hour and a half, not for fifteen hours.
- A screenshot flies into the pill once, not twice.
- The preview of a colour stays in sight while you pick it.

Most of this was made by people who joined in since the last version. Thank you @yanexx01, @W4L0KI, @marotherwise, @ardakrt, @till-tus,
@AetherLapse, @usopp-sama, @VitorAf0nso, @desmonub, @juminai, @MihCWats, @samu-el, @Kukzze, @yrCodem, @uqruu8, @arex6240,
@Jnyananjan, @dlndaii, @n3vzery, @electr0x0 and everyone who wrote down what went wrong!

## 0.4.1

### Fixed

- Maximized windows end where the bar begins. The space for the bar was not kept before, so it covered their edge.
- Pinned programs like Steam and Proton VPN have their icon back, and open with a click.
- Icons of programs in the background stay in the list. Some of them, Proton VPN for one, were gone after a moment.
- Windows of programs that run as administrator come back when you click them on the bar.
- Pins keep the order they have on the Windows taskbar, also when some of the programs are open already.
- Smooth no longer closes right after its start on some versions of Windows when there are a few notifications.
- The bar no longer waits for the Windows taskbar to answer. That could make it hang, most of all on older versions of Windows 11.
- Events that repeat every month show all their dates, and "the second Tuesday" or "the last working day" are understood.

### Better

- Win+B goes to the icons of programs in the background. The arrow keys move between them, and Shift+F10 or the menu key opens their
  menu.

Most of this comes from people who found the cause or sent the fix. Thank you @sakazux, @sh-ayu, @pyrosensei, @pabloescobar-reborn,
@sivasaiboggu and @MortezaFp!

## 0.4.0

### New

- Win+V opens what you copied: texts, links, colours, files, and pictures large enough to see. Type to search, and Enter puts it
  right where you were typing. What you need often can be kept for good.
- A screenshot flies into the pill and waits there for a few seconds. Drag it into a chat or a folder, or point at it for a closer
  look and draw on it. It goes away by itself and stays in the list. If you would rather not see it, there is a switch under
  *Settings → Notifications*.
- Everything in the list can be dragged out into any program.

### Better

- The bar no longer comes out over a game or a video in full screen when the pointer gets to the edge of the screen.

## 0.3.1

### Better

- A program started from Start, from search or from the bar has the keyboard at once. Before, you often had to click into it first,
  most of all with browsers.

## 0.3.0

### New

- The menu of an app in Start and in search opens the location of its file, and uninstalls it after a question. Apps from the Store
  also have a way to their settings there.
- The menu of an app on the bar opens the location of its file too.

### Better

- Menus over a panel are frosted, so that the text under them no longer shines through.

## 0.2.0

The first version to download, and the first that can replace itself with the next one.

### New

- Smooth looks for new versions. The pill says when there is one, a click shows what is new, and one more click brings it. If the
  new version does not start, the old one takes its place again.
- Windows can be moved by dragging their preview out of the bar, also to another screen.
- The agents of T3 Code can speak up in the pill when they need an answer. It is off until you switch it on under Notifications.
- Apps found by searching can be pinned to Start.

### Better

- Alt+Tab lays windows out wider than tall, so two or three of them are next to each other.
- A bar that hides comes back faster, and spreads out from where the pointer is.
- AI limits take less room: small rings on the bar, everything else after a click.
