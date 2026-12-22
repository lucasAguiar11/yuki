### v0.36.0

##### Features

- Permitir copiar contexto de falhas de envio

##### Bug Fixes

- Definir timeout padrão de 30 segundos
- Box the request a failed send carries

### v0.35.0

##### Features

- Show a failed send as its log, with cause and fix
- Name the key file in the client certificate log line

##### Bug Fixes

- Say when a client certificate's key doesn't match it

### v0.34.0

##### Features

- Notify when a webhook arrives in the background
- Add a menu bar item for forwards, inbox and requests
- Presume the JSON pager, configurable per folder/request

### v0.33.0

##### Features

- Delete an untouched new request when its tab closes
- Show settings and environments as a tab
- Add a close button to side panels
- Open requests in their own tab and fold folders on click
- New requests inherit their folder's auth
- Show JSON lists as a table with filter and pager

##### Bug Fixes

- Upgrade rsa to 0.10 against timing attacks
- Bump rustls and cookie for security advisories
- Keep the editor open on tab clicks and show it for unsent requests
- Lowercase command names
- Show templates in secret fields unmasked
- Widen the method menu so OPTIONS fits
- Log the automatic Content-Type header
- Suggest a free name and confirm before replacing a variable
- Reuse a source's stored response instead of re-sending it

### v0.32.0

##### Features

- Suggest a conventional commit message

### v0.31.2

##### Bug Fixes

- Wrap rows and shrink the section list on narrow screens
- Don't rebuild a tab whose only change is its saved timestamp

### v0.31.1

##### Bug Fixes

- Clip the center so wide rows don't paint over the right panel

### v0.31.0

##### Features

- Window glass slider and a matte Yuki Violet theme

### v0.30.0

##### Features

- Cursor Dark, CodeSandbox and Vesper themes
- OLED and classic themes, clearer theme settings
- Light theme, theme files and an in-app color editor
- Port forwards, webhook inbox, load runs, import and git as tools
- Pick several files and import environments from their screen

### v0.29.0

##### Features

- Generate CPF and CNPJ without the mask

### v0.28.0

##### Features

- App icon with its own dark and tinted variants

### v0.27.0

##### Features

- Pick the kube context from a select
- Run kubectl and ssh port forwards from a panel

##### Bug Fixes

- Show loading and the whole kubectl error in the cluster picker

### v0.26.0

##### Features

- New logo with Yuki's mask and a >_ muzzle

### v0.25.0

##### Features

- Receive webhooks on a local and public url
- Show release notes after an update and in about

### v0.24.0

##### Features

- Bump a counter variable before each send

### v0.23.0

##### Features

- Export only the folders you pick

### v0.22.1

##### Bug Fixes

- Keep syntax colors after a bare template

### v0.22.0

##### Features

- Send requests through an HTTP or SOCKS5 proxy

### v0.21.1

##### Bug Fixes

- Find the latest release without the GitHub API

### v0.21.0

##### Features

- Add a developer toolbox panel

### v0.20.0

##### Features

- Format the XML body

### v0.19.0

##### Features

- Focar a barra lateral numa pasta
- Incluir certificados TLS na cópia para LLM
- Mostrar o PDF embutido numa página HTML
- Escolher o certificado de cliente pelo host
- Enviar body XML compactado

##### Bug Fixes

- Apresentar certificado a servidores que renegociam o TLS

### v0.18.0

##### Features

- Importar para uma pasta de qualquer workspace
- Enviar certificado de cliente (mTLS) por workspace

### v0.17.0

##### Features

- Renomear variável em todo o workspace pelo painel

### v0.16.0

##### Features

- Mostrar pastas e rota em duas linhas no ⌘P
- Abrir request em aba de prévia com um clique

### v0.15.0

##### Features

- Abrir a aba params com ⌘-clique no :param da URL
- Recarregar o workspace do disco ao focar a janela
- Buscar pela URL e mostrar a rota no ⌘P

##### Bug Fixes

- Reconhecer variáveis com hífen nos chips

### v0.14.0

##### Features

- Escolher se workspaces abrem nesta janela ou numa nova
- Adicionar configurações gerais para todos os workspaces
- Recolher a resposta para a lateral quando ela está ao lado
- Oferecer importar o cURL da área de transferência
- Mostrar sempre a aba params

##### Bug Fixes

- Enviar o Content-Type certo em uploads de arquivo

### v0.13.0

##### Features

- Editar o user-agent do workspace nas configurações
- Enviar User-Agent Yuki quando nenhum header define um

### v0.12.0

##### Features

- Configurar timeout e redirects e rodar carga por request
- Mostrar chips de variáveis no body
- Abrir a origem da variável com ⌘-clique e detalhar os chips
- Expor a leitura de um campo da última resposta salva

### v0.11.1

##### Bug Fixes

- Adicionar espaçamento interno à visualização das notas

### v0.11.0

##### Features

- Copiar o seletor de um campo da resposta JSON

##### Bug Fixes

- Mostrar a causa real das falhas de conexão

### v0.10.0

##### Features

- Abrir workspaces em várias janelas

##### Bug Fixes

- Rolar a barra de abas até a aba em exibição

### v0.9.0

##### Features

- Copiar request e resposta como contexto para LLM
- Histórico de envios em lista e ícone de baixar
- Desfazer alterações pelo botão direito com confirmação
- Ver o diff de cada alteração e agrupar por pasta no painel
- Mostrar nas pastas as mudanças git dos itens dentro delas

##### Bug Fixes

- Recarregar workspaces quando um agente os altera
- Notificar ao criar workspace ou definir sua autenticação

### v0.8.0

##### Features

- Visualizar e baixar respostas (PDF, imagens, CSV)
- Permitir colapsar a resposta com ⌘J
- Adicionar botão de exportar em configurações → workspace

##### Bug Fixes

- Aceitar response.body sem $ dos workspaces do Voleeo

### v0.7.0

##### Features

- Add an option to accept invalid TLS certificates
- Turn a pasted cURL into the request

### v0.6.0

##### Features

- Show an older request from history with restore
- Add first moves to the welcome screen
- Reveal tokens in the timeline on demand
- Keep the edited request in response history
- Show the request file diff against the last commit
- Mark response lines changed since the previous response
- Indent XML responses

### v0.5.0

##### Features

- Strip comments from JSON bodies before sending
- Add request variations
- Rename the open folder with Enter
- Add tab context menu to close all, others, left or right
- Add folder/workspace tabs and $response autocomplete
- Restore window, panels and open tabs on launch
- Preview HTML responses
- Add folder.set_auth and workspace.set_auth tools
- Resolve inherited folder/workspace auth and headers on send
- Keep folder notes in folder_{id}.md
- Atualizar o logo e o ícone do dock
- Keep all workspaces in one folder chosen in settings

##### Bug Fixes

- Reload open tabs after MCP edits
- List requests from collapsed folders in the finder

### v0.4.0

##### Features

- Place the response below or beside the request
- Move the URL query into the params tab
- Turn response fields into pointer variables ($response.body)
- Open function autocomplete on $ with samples and scrolling
- Add in-app MCP setup with per-client snippets

### v0.3.0

##### Features

- Add $-prefixed template functions for fake values
- Re-check for updates every 6h while the app is open
- Path params tab and URL badges for :name segments
- Reorder open tabs via drag and drop
- Collapse and expand all sidebar folders
- Import and export collections from palette and welcome
- Export to Insomnia and Yaak, strip bundle secrets
- Import Voleeo bundles and Insomnia v5 with inherited auth

##### Bug Fixes

- Keep the URL query when only path params are set
- Keep outer auth on Postman scopes without auth

### v0.2.0

##### Features

- Adicionar atalho para reportar bug no GitHub
- Escolher a família das fontes e restaurar o padrão
- Abrir pasta como workspace e permitir mover a pasta
- Adicionar tela sobre com busca manual de atualizações
- Atualizar pelo github releases com chip na barra de status
- Ativar o mcp com indicador na barra de status
- Contar agentes conectados no servidor
- Adicionar ponte stdio para o socket do servidor
- Mostrar a yuki dormindo no painel sem resposta
- Marcar workspace atual com patinha na paleta
- Listar workspaces na tela inicial com patinha no ativo
- Usar a yuki como ícone do dock
- Adicionar logo da yuki na tela inicial e nos readmes
- Formatar o body json com um botão
- Localizar o request atual na árvore
- Adicionar aba de notas em markdown no request
- Associar req_{id}.md ao request no painel git
- Expor notas do request em request.get/create/update
- Guardar notas do request em req_{id}.md
- Copiar request como cURL
- Abrir configurações pela engrenagem da barra de título
- Escolher o idioma da interface nas configurações
- Adicionar tela de configurações no ⌘,
- Ler e gravar a allowlist de env do shell por workspace
- Traduzir a interface com rust-i18n (en + pt-BR)
- Colorir ambientes para identificar o ativo
- Cadastrar ambientes e variáveis na tela ⌘⌥E
- Integrar git por workspace no painel ⌘⇧G
- Salvar edições do request automaticamente
- Editar auth do request e obter token oauth2
- Realçar sintaxe de xml, html e graphql
- Mostrar tempo e timeline do request enviado
- Criar, renomear, duplicar, mover e excluir itens da árvore
- Expor order_after do RequestStore
- Editar todos os formatos de body e autocompletar variáveis
- Adicionar app desktop gpui do yuki
- Adicionar crates yuki-* derivados do voleeo

##### Bug Fixes

- Instalar cargo-about com a feature cli
- Manter altura fixa das linhas da árvore com overflow
- Repintar a seleção da timeline durante o arrasto
- Manter query string da URL quando não há lista de params

