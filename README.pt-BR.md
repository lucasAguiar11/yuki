<img src="app/assets/logo.svg" width="96" alt="Yuki">

# Yuki

[English](README.md) · **Português**

Um console de APIs nativo para macOS, feito para o teclado, escrito em Rust sobre GPUI: uma alternativa open source ao Postman. Um documento por request (`GET ▸ url`), monoespaçado onde há dado, cor só onde ela significa algo. Site: [lucasaguiar11.github.io/yuki](https://lucasaguiar11.github.io/yuki/).

Baixe o `Yuki-macos-aarch64.dmg` (Apple Silicon) ou o `Yuki-macos-x86_64.dmg` (Intel) do [último release](https://github.com/lucasAguiar11/yuki/releases/latest) e arraste o Yuki para Aplicativos (depois ele se atualiza sozinho: um chip `✓ vX · novidades` na linha de status mostra o que mudou, e configurações → sobre → changelog tem as notas de cada versão), ou rode a partir do código.

**Primeira abertura.** O Yuki ainda não é assinado com um certificado Apple Developer nem notarizado, então o macOS se recusa a abri-lo da primeira vez ("A Apple não pôde verificar…"). Libere uma vez, na mão: tente abri-lo e depois vá em Ajustes do Sistema → Privacidade e Segurança → **Abrir Mesmo Assim**. Ou pelo terminal:

```bash
xattr -dr com.apple.quarantine /Applications/Yuki.app
```

As atualizações instaladas pelo próprio Yuki não precisam desse passo.

## Rodar

```bash
cargo run -p yuki                        # dev
YUKI_DATA_DIR=/tmp/yk cargo run -p yuki  # diretório de dados isolado
YUKI_LANG=pt-BR cargo run -p yuki        # força um idioma da interface (padrão: o do sistema)
cargo build --release -p yuki
```

## Atalhos

| Tecla | Ação |
|---|---|
| ⌘↵ | enviar request |
| ⌘P / ⌘⇧P / ⌘O | ir para request / comandos / trocar de workspace |
| ⌘⇧O | abrir um workspace em nova janela (ou ⌘-clique / botão direito num workspace da tela inicial); um workspace já aberto em outra janela vem para a frente |
| ⌘N / ⌘⇧N | novo request / nova pasta |
| ⌘E | mostrar/ocultar o editor do request |
| ⌘⌥L | resposta ao lado / abaixo do request |
| ⌘⇧E | painel de variáveis |
| ⌘⌥E | ambientes e variáveis |
| ⌘⇧G | painel do git |
| ⌘⇧T | ferramentas: base64, JWT, URL, hashes, timestamps, QR code, senha, UUID |
| ⌘⇧I | inbox de webhooks |
| ⌘⇧F | port forwards |
| ⌘, | configurações: geral (todos os workspaces), workspace, aparência, tema |
| ⌘B | mostrar/ocultar a barra lateral |
| ⌘W / ⌃⇥ / ⌃⇧⇥ | fechar / próxima / aba anterior |
| ⌘S | salvar agora (as edições já salvam sozinhas) |

## Dados

Tudo fica em `~/Library/Application Support/dev.yuki` (troque com `YUKI_DATA_DIR`) como YAML legível: uma pasta por workspace, cada uma um repositório git próprio. Um workspace também pode morar numa pasta sua (um repositório, a pasta de um projeto): ⌘O → **+ abrir pasta…** cria um workspace novo numa pasta vazia ou abre o que já existe nela (um clone, por exemplo); o Yuki só guarda um link para ela. Configurações → workspace mostra onde ele está, e **mover…** leva tudo, `.git` incluso, para outra pasta vazia. Configurações → geral → **pasta dos workspaces** coloca todos numa pasta sua (uma subpasta para cada, com o nome do workspace); imports novos também caem lá. Workspaces do Voleeo podem ser importados (copiados, nunca linkados) pela paleta de comandos.

## Configurações

**Geral** vale para todos os workspaces nesta máquina (nunca vai para o git); **workspace** vale para um. Quando os dois definem algo, eles se combinam assim:

| Configuração | Geral + workspace |
|---|---|
| user-agent | o do workspace (o header `User-Agent` dele) vence; vazio usa o do geral; vazio lá envia `Yuki`. Um header no request ou na pasta vence os dois. |
| certificados | cada workspace escolhe **como o geral**, **aceitar inválidos** ou **verificar**; só **como o geral** segue a opção do geral |
| dns | as linhas se somam; para o mesmo host, a linha do workspace vence |
| env do shell | os nomes se somam |

Geral também define como os workspaces abrem: **nesta janela** ou **numa nova janela** (⌘O e a lista da tela inicial; ⌘⇧O e ⌘-clique fazem o outro). Agentes enviando via MCP seguem as mesmas regras.

**Proxy.** Configurações → geral → **proxy** manda todo request por um proxy HTTP, HTTPS ou SOCKS5 (`http://proxy.corp:3128`, `socks5://127.0.0.1:1080`; `usuario:senha@` antes do host se ele pedir login). `localhost`, `127.x` e hosts com uma linha em **dns** vão direto. Vazio conecta direto. A aba **log** do request mostra por qual proxy o envio passou. Fica só nesta máquina, nunca vai para o git; NTLM, WebSocket, gRPC, o "obter token" do OAuth e o atualizador ainda não usam.

**Certificados de cliente (mTLS).** Configurações → workspace → **certificados de cliente**: **+ adicionar certificado** escolhe um certificado PEM; **escolher** na coluna **chave** da linha escolhe a chave dele (deixe como está se o arquivo tem os dois), e o **host** da linha diz para qual servidor ele vale (`dce.fazenda.pr.gov.br`). Um envio usa a linha do seu host, senão a que ficou sem host; o certificado é apresentado quando o servidor pede, e a aba **log** do request mostra qual foi. Chaves PKCS#8 (`BEGIN PRIVATE KEY`) também funcionam com servidores que pedem no meio da conexão (IIS, APIs de governo). Fica só nesta máquina, nunca vai para o git. NTLM, WebSocket e gRPC ainda não usam.

**Temas.** Configurações → **tema** escolhe o **modo** — **escuro** (padrão), **claro** ou **sistema** (segue o macOS e troca junto com ele) — e um tema para cada: **Yuki Console** e **Yuki OLED** (escuros; o OLED é preto puro), **Yuki Violet** (escuro fosco, destaques em roxo) e **Yuki Paper** (claro) vêm com o app, além de paletas clássicas: Dracula, Nord, One Dark, Tokyo Night, Gruvbox (escuro e claro), Catppuccin (Mocha e Latte), GitHub (escuro e claro), Cursor Dark, CodeSandbox, Vesper e Solarized Light. **Vidro**, uma barra de desligado a 70%, deixa a área de trabalho aparecer desfocada pela janela com qualquer tema; um arquivo de tema cujo `background` tenha alfa abaixo de `ff` também faz isso. Seus temas são arquivos JSON em `themes/` dentro da pasta de dados (**mostrar no Finder** abre ela), no mesmo formato dos que vêm no app (`app/themes/yuki-console.json`); o Yuki lê esses arquivos quando ganha foco, e um arquivo que não abre aparece listado ali. Abaixo das escolhas ficam todas as cores do tema em uso: os que vêm no app são só leitura, **duplicar para editar** copia um para a sua pasta; clique numa cor para digitar o hex ou escolher — o app muda enquanto você edita e o arquivo é salvo logo depois. As fontes continuam as de aparência.

## Variáveis e funções

`{{ NOME }}` na URL, params, headers, body ou auth é resolvido no envio a partir do ambiente ativo (e das variáveis da pasta). Funções começam com `$` e geram um valor novo a cada ocorrência: `{{ $fake.fullName() }}`, `firstName`, `lastName`, `email`, `phone`, `cpf`, `cnpj` (com máscara; `cpfDigits`, `cnpjDigits` só com dígitos), `uuid`, `lorem`, `number`, `password`, `date`, `username`, `company`, `street`, `city`, `zipCode`, `jobTitle`, `url` (todas `$fake.*`), além de `{{ $uuid.v4() }}` e `{{ $timestamp.iso() }}` / `unix` / `unixMs` / `date` / `time`. Digite `$` para escolher uma (a lista mostra um exemplo de cada); a aba **log** da resposta mostra os valores enviados.

**Valores de uma resposta.** Clique num valor de uma resposta JSON (o `access_token` de um login, por exemplo) e use `→ variável` (⌥↵): dê um nome e o ambiente ativo ganha `TOKEN = {{ $response.body(requestId="…", selector="$.data.access_token") }}` (um nome já em uso ganha sufixo, `TOKEN_2`; digitar um existente pede um segundo ↵ antes de substituir). Funciona como ponteiro para a última resposta do login: envie o login de novo para ter um token novo. Um login que nunca foi enviado é enviado antes, uma vez; depois disso ele não se repete por trás, porque uma origem pode ter efeitos colaterais (um pedido, um SMS). A barra abaixo da resposta lista as variáveis que a leem (✕ remove).

Sem variável: em qualquer campo de template — inclusive o auth de uma pasta ou do workspace — digite `$response.` e o autocomplete lista os campos da última resposta JSON de cada request (`login › $.accessToken`); continue digitando para filtrar, `$response.login.token` (nome do request, depois o campo). Só `$` oferece `$response.…` no topo, e `$token` sozinho também acha os campos. Escolher um insere o mesmo ponteiro `$response.body(…)`.

**Aba de prévia.** Clicar num request abre ele numa aba de prévia (nome em itálico) que o próximo clique substitui, então navegar pela árvore não acumula abas. Clique duas vezes (na barra lateral ou na aba), edite ou envie e a aba fica.

**Focar numa pasta.** Botão direito numa pasta → **focar nesta pasta**: a barra lateral mostra só o que está dentro dela, sob uma barra `pasta / subpasta ✕` (o ✕ volta a mostrar a árvore inteira). Requests e pastas novos nascem dentro dela, o foco é lembrado por workspace e o ⌘P continua achando todos os requests; localizar um request de fora sai do foco.

**Pastas e o workspace.** Clicar numa pasta expande/recolhe; o ⚙ dela (ou botão direito → **auth e headers da pasta…**) a abre numa aba: auth, variáveis, headers e notas valem para todos os requests dela e das subpastas. Um request com auth `herdar` — o padrão dos novos — envia a auth da pasta mais próxima, senão a do workspace; headers se somam workspace → pastas → request, e o mais próximo vence quando o nome se repete. Botão direito na área vazia da barra lateral → **auth e headers do workspace…** edita o nível do workspace.

**Variações.** Um request, vários jeitos de enviar — tokens de `admin` e de `user`, por exemplo — em vez de duplicar. O chip `base ▾` à esquerda das abas do request lista as variações: **nova variação…** copia o que está na tela (URL, params, headers, body, auth) para uma variação nova e a deixa ativa. Cada variação é independente: editar uma nunca muda a base nem as outras, e editar a base nunca muda as variações. Escolha uma variação para enviá-la. A variação ativa fica salva no arquivo do request, então o time compartilha a escolha. Via MCP, `request.send` aceita `variation` (nome ou id). Exportar para Postman, Insomnia ou Yaak transforma cada variação num request próprio logo depois da base (`me · admin`); um bundle do Voleeo as mantém como variações.

**Comentários no body JSON.** `// …` e `/* … */` num body JSON ficam salvos no request mas saem no envio (junto com uma vírgula que sobrar antes de `}` ou `]`), então dá para comentar um campo.

**Configurações do request e carga.** A aba `config` de um request define o **timeout** (ms, da conexão ao último byte do body; em branco, usa o padrão de 30.000 ms) e os **redirects** (seguir ou não — desligado, o 3xx é a resposta — e o máximo a seguir, 10 por padrão); ficam salvos no arquivo do request. **Carga** envia o request N vezes, P de cada vez, e mostra a contagem por status, os erros, tempo mín / médio / p50 / p95 / máx e requests por segundo. O request é resolvido uma vez, então todo envio leva os mesmos valores (`$fake` inclusive). Uma resposta vai para o histórico (o primeiro 2xx); a aba **log** dela lista cada envio na ordem em que terminou (número, status ou erro, tempo) — ▸ abre o request e a resposta daquele envio (headers, bodies) — e depois o resumo da carga. Fica guardada com a resposta, então o histórico a reabre.

**XML compactado.** Web services fiscais (SEFAZ: NF-e, DC-e…) rejeitam XML com quebras de linha ou espaços entre as tags. Marque **xml → enviar compactado** na aba `config` do request: o editor continua indentado e o envio (histórico e **log** inclusos) sai sem esses espaços. Texto dentro das tags, CDATA e comentários ficam como estão. XML assinado precisa ser assinado já compactado.

**JSON como tabela.** Quando uma resposta JSON traz uma lista de objetos (a raiz, `items`, `data`…), a aba **visualizar** mostra como tabela: uma linha por objeto, uma coluna por campo. **filtrar linhas** mantém as linhas em que alguma célula tem o texto; um clique numa célula mostra o valor completo embaixo da tabela, selecionável, com **copiar** (JSON guardado dentro de uma string aparece indentado). Quando o request ou a resposta indicam paginação, **‹ página 1 / 7129 ›** troca o parâmetro de página do request pela página seguinte ou anterior e envia. Os campos são presumidos: o parâmetro é o de página que o request já envia (`page`, `pageNumber`…, senão `page`); o total vem de `totalPages`, `pageCount` ou `lastPage`, ou do total de itens dividido pelo tamanho da página (`total`/`totalItems` ÷ `limit`/`per_page`), no topo ou um objeto abaixo (`pagination`, `meta`); sem página na query, a atual vem do corpo. Quando o palpite erra, configure em **páginas** na aba da pasta (vale para as requests e subpastas dela) ou na aba **config** do request (vence a da pasta). Na aba **body**, **expandir strings** mostra como objeto o JSON guardado dentro de campos de texto — só na visualização: copiar e **→ variável** continuam usando o corpo como chegou.

**Contadores.** Um cenário que não pode colidir com o anterior (`"externalCode": "yuki-{{run}}"`) começa cada rodada com um número novo. No primeiro request, clique com o botão direito no chip `run` (URL, headers ou body) → **+1 antes de cada envio**: cada envio desse request soma um a ela antes de resolver — `001` → `002`, zeros mantidos, `999` → `1000` — então ele já sai com o valor novo e os requests seguintes leem o mesmo. O chip ganha um ponto e a linha abaixo da URL mostra `↑ run 010`, o valor com que o próximo envio sai; botão direito no chip de novo para desligar. O valor muda onde está definido: a pasta mais próxima que o tem, senão o ambiente ativo, senão o global. Valores que não são só números ficam como estão. Envios pelo MCP também contam; copiar como cURL não.

## Importar / exportar

⌘⇧P → **Importar coleção…** (ou ⌘O → **+ importar coleção…**) lê um bundle do Voleeo, Yaak, Postman (v2.0/2.1), Insomnia (v4 JSON ou v5 YAML), OpenAPI/Swagger ou Bruno: escolha na árvore o que entra, num workspace novo ou numa pasta de qualquer workspace existente. Auth e headers definidos na coleção ou numa pasta são copiados para cada request. **Exportar workspace…** grava o workspace aberto como Voleeo, Yaak, Postman (ambientes em arquivos ao lado) ou Insomnia v4; marque **pastas** para exportar só elas (com suas subpastas; as pastas acima delas vão junto pelo auth, headers e variáveis que repassam), ou clique com o botão direito numa pasta → **exportar pasta…**. Valores secretos saem vazios, a não ser que você marque **incluir segredos**.

Um comando `curl …` colado na barra de URL (o **Copy as cURL** do DevTools, a documentação de uma API) vira o request aberto: método, URL e query, headers, body e basic auth. Copie um em qualquer lugar e volte ao Yuki: **▸ importar cURL** aparece na barra de status e o transforma num request novo com um clique (✕ dispensa).

## Inbox de webhooks

⌘⇧I (ou o ícone de webhook na barra de status) → **▸ ouvir** abre uma porta nesta máquina (`http://127.0.0.1:PORTA`, clique copia) e lista cada request que chega, o mais novo primeiro: método, caminho e hora. Escolha um para ver o body (com cores, JSON indentado) ou os headers (selecione e ⌘C); **cURL** copia como comando, **salvar** vira um request no workspace e **▸ reenviar** manda de novo — mesmo método, caminho, headers e body — para a base de **reenviar a** (o seu servidor local, por exemplo). Todo request recebe a **resposta**: `200` com body vazio, a não ser que você mude; `{{body.campo}}` e `{{query.nome}}` no body da resposta pegam esse valor do request, para provedores que pedem um challenge de volta (`{{query.hub.challenge}}` na Meta, `{{body.challenge}}` no Slack). **▸ url pública** roda um túnel e mostra o endereço `https://` para o provedor chamar; configurações → geral → **túnel do inbox** escolhe qual:

| Túnel | Precisa de | Endereço |
|---|---|---|
| **localhost.run** (padrão) | nada: o `ssh` que vem no macOS, sem conta | muda a cada vez e de tempos em tempos; o plano grátis é desacelerado |
| **ngrok** | `brew install ngrok`, depois `ngrok config add-authtoken <token>` uma vez (as configurações dizem se ele foi encontrado) | fixo com o seu domínio grátis em dashboard.ngrok.com → Domains; um novo a cada vez se ficar vazio |
| **comando** | o que ele rodar, com `{port}` sendo a porta local (`cloudflared tunnel --url http://127.0.0.1:{port}`) | o primeiro endereço `https://` sem caminho que ele imprime |

Os payloads passam pelo servidor do provedor do túnel. Bodies ficam até 1 MB e os últimos 200 requests, só em memória. Fechar o painel continua ouvindo (um ponto verde no ícone de webhook); **■ parar**, fechar a janela ou sair encerra o listener e o túnel.

## Port forwards

⌘⇧F (ou o ícone de cabo na barra de status) lista os port forwards do workspace: um serviço do cluster ou uma porta atrás de `ssh` acessível em `127.0.0.1`, para os serviços que você roda local. **+ do cluster** escolhe um context do kube e lista as portas dos serviços dele (`kubectl get svc -A`); cada um que você escolhe entra com a própria porta como local, ou com a próxima livre quando ela está ocupada. **+ kubectl** e **+ ssh** adicionam um em branco; clique numa linha para editá-la.

| Tipo | Roda |
|---|---|
| **kubectl** | `kubectl --context C -n N port-forward --address 127.0.0.1 svc/x LOCAL:REMOTA` |
| **ssh** | `ssh -N -L 127.0.0.1:LOCAL:HOST_REMOTO:REMOTA HOST` (chave ou agent: sem pedir senha) |

**▸** inicia um, **▸ todos** todos os completos. Ele fica no ar (verde) quando a porta local responde. Se nunca subir, a linha mostra o motivo (login expirado, sem VPN, nome errado); depois de ter ficado no ar, ele reconecta sozinho quando cai (um pod reiniciado), tentando de novo após 1 s até a cada 30 s. Uma porta em que outro processo já escuta aparece com o dono dela. Contexts com `prod` no nome são marcados com ⚠. A lista fica só nesta máquina (`portForwards` no `workspace-settings.yaml`, nunca no git); os forwards seguem rodando entre workspaces e janelas, e param quando a Yuki fecha. Também dá para ligar e parar pela [barra de menus](#barra-de-menus).

## Barra de menus

O gato da Yuki fica na barra de menus do macOS enquanto o app roda, e fechar a última janela o mantém rodando lá (para sair, ⌘Q ou **sair da Yuki**). O menu dele lista:

- **requests** fixadas com clique direito → **fixar na barra de menus**: um clique envia (pelo mesmo caminho do app, no ambiente do workspace) e mostra o status e o tempo ao lado. As fixadas ficam só nesta máquina (`settings.yaml`).
- **port forwards** de todos os workspaces: um clique liga um parado ou para um no ar (✓). O gato fica vermelho enquanto um falha e laranja enquanto um reconecta.
- **inbox** de cada janela aberta: começar ou parar de ouvir, copiar a URL, o último request recebido. Um request que chega com a janela dele fora da frente também aparece como notificação do macOS (só no `Yuki.app`).
- **abrir janela** e **sair da Yuki**.

## MCP

Com o Yuki aberto, agentes de IA podem listar, criar, editar e enviar seus requests (HTTP, WebSocket, gRPC), ambientes, cookies, histórico e snapshots por MCP. O cliente executa `yuki mcp`, uma ponte stdio para o app aberto — sem token nem porta para configurar.

Eles também usam o que vive no app: iniciam e param os **port forwards** que você salvou (`forward.*`; nunca criam um, nunca num contexto `prod`), ligam a **inbox de webhooks** e leem o que chegou (`inbox.*`, inclusive o túnel público que você configurou), rodam um **teste de carga** (`request.load`), **importam** um arquivo de coleção (`workspace.import`) e fazem **commit/pull** de um workspace (`git.*`; conflitos do pull ficam para você no painel git).

**1. Ache o binário.** App instalado: `/Applications/Yuki.app/Contents/MacOS/yuki`. Do código-fonte: `target/release/yuki` (depois de `cargo build --release -p yuki`). Use o caminho absoluto.

**2. Adicione ao seu cliente** — o mais fácil é pelo app: clique em `● mcp` na barra de status (ou configurações → agentes (mcp)), escolha o cliente e copie o trecho, já com o caminho deste binário. À mão (compilou do código-fonte? troque pelo seu caminho):

| Cliente | Configuração |
|---|---|
| Claude Code | `claude mcp add -s user yuki -- /Applications/Yuki.app/Contents/MacOS/yuki mcp` |
| Codex | `codex mcp add yuki -- /Applications/Yuki.app/Contents/MacOS/yuki mcp` |
| Cursor | `~/.cursor/mcp.json` (ou `.cursor/mcp.json` num projeto), JSON abaixo |
| Claude Desktop | `~/Library/Application Support/Claude/claude_desktop_config.json`, JSON abaixo; reinicie o app |

```json
{ "mcpServers": { "yuki": { "command": "/Applications/Yuki.app/Contents/MacOS/yuki", "args": ["mcp"] } } }
```

**3. Deixe o Yuki aberto.** `● mcp` na barra de status fica verde com o servidor no ar (com o número de agentes conectados) e vermelho se ele não subiu. Peça ao agente "liste meus workspaces do Yuki" para testar.

- `open Yuki once` — o app nunca rodou com esse diretório de dados: abra-o e tente de novo.
- `is Yuki running? no socket` — o app está fechado: abra-o; o cliente reconecta na próxima vez que iniciar.
- Roda o Yuki com `YUKI_DATA_DIR`? Passe o mesmo valor para a ponte: `"env": { "YUKI_DATA_DIR": "/tmp/yk" }` no JSON, `-e YUKI_DATA_DIR=…` (Claude Code) ou `--env YUKI_DATA_DIR=…` (Codex).

Edições do agente aparecem na barra lateral na hora; um request já aberto numa aba mantém o que tinha até você reabri-lo.

## Contribuindo

Issues e pull requests são bem-vindos: veja o [CONTRIBUTING.md](CONTRIBUTING.md) (em inglês). Problemas de segurança vão pelo [SECURITY.md](SECURITY.md), nunca numa issue pública.

## Licença

MIT — veja [LICENSE](LICENSE) e [NOTICE](NOTICE). Os crates do motor (`crates/yuki-*`) derivam do Voleeo. O código é totalmente aberto; o uso comercial dos binários oficiais segue os [termos](docs/legal/TERMS.pt-BR.md).
