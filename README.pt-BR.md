<div align="center">

<img src="assets/banner.png" alt="PrunkiE: todos os modelos, uma conversa" width="100%">

<a href="https://github.com/ElChefZ/PrunkiE/releases/download/v1.13.3/PrunkiE_1.13.3_x64-setup.exe"><img src="https://img.shields.io/badge/Baixar%20para%20Windows-PrunkiE%201.13.3-2ea44f?style=for-the-badge" alt="Baixar o PrunkiE 1.13.3 para Windows" height="40"></a>

[English](README.md) · **🌐 Português (BR)** · [Español](README.es.md) · <a href="../../releases">Todas as versões</a> · <a href="#apoie-o-projeto">Apoie o projeto</a>

<img src="assets/screenshots/switch-models.png" alt="Conversa no PrunkiE trocando de modelo no meio" width="100%">

</div>

# PrunkiE

App desktop (Tauri 2 + Rust) para conversar com vários modelos de IA em um terminal só,
alternando de modelo sem perder a conversa.

Claude, OpenAI e Gemini (com a sua própria chave de API), modelos locais no motor embutido (llama.cpp com Vulkan) ou pelo Ollama, tudo no mesmo chat. Também tem modo agente com código isolado, pesquisa na web, voz, imagem local e projetos com arquivos.

## 🛡️ Feito com a segurança do usuário em primeiro lugar

Apps de IA leem seus arquivos, rodam código e abrem links. Isso é poderoso e arriscado: uma página ou um documento pode esconder instruções para o modelo vazar seus dados. **O PrunkiE foi pensado para te proteger**, e toda versão passa por uma auditoria de segurança antes de sair.

**Seus dados ficam com você**
- Modelos locais rodam 100% no seu PC e funcionam sem internet. Conversas, memória e arquivos ficam só no seu computador.
- Sem conta, sem anúncios, sem telemetria.
- As chaves de API ficam no Gerenciador de Credenciais do Windows. Nunca vão para arquivo nem para a interface do app.

**O agente não age sozinho**
- Todo código que o modelo quer rodar aparece inteiro na tela e espera o seu OK. Não existe "permitir sempre".
- O código aprovado roda sempre numa área isolada do Windows (AppContainer + Job Object). Só enxerga a pasta do projeto, fica sem internet a não ser que você libere naquela vez, e tem limite de memória e de processos. Não existe plano B sem isolamento.
- A confirmação destaca código arriscado: acesso à internet, credenciais ou caminhos fora do projeto.
- O código não herda variáveis de ambiente com cara de segredo (`KEY`, `TOKEN`, `SECRET`), e o agente se recusa a ler arquivos de chave como `.env`, `.pem` ou `id_rsa`.

**Proteção contra instruções escondidas e vazamento**
- Links que não vieram de você (por exemplo, de uma página que o modelo leu) pedem confirmação antes de abrir, para que instruções escondidas não mandem seus dados para fora.
- Texto de páginas, arquivos e repositórios é tratado como dado, não como ordem, e não consegue fechar as marcas do próprio app.
- Nomes de arquivo sugeridos pelo modelo são tratados como hostis: sem `..`, sem caminho absoluto, e tudo fica dentro da pasta do projeto.
- A pesquisa na web recusa endereços da sua rede local. A interface bloqueia imagens remotas e roda com uma Content Security Policy rígida.

**Todo modelo baixado é conferido**
- Origem, integridade SHA-256 presa ao commit exato do repositório e formato dos pesos (formatos que podem levar código, como pickle, são bloqueados).
- O template é varrido atrás de instruções escondidas e caracteres invisíveis, e o arquivo passa pelo Microsoft Defender.

**Padrões seguros**
- O servidor local compatível com OpenAI vem desligado, atende só `127.0.0.1`, sempre exige a chave e recusa pedidos vindos de páginas da web.

**Limites, sem esconder:** o instalador ainda não tem assinatura digital (veja abaixo), e o código que você aprova pode alterar arquivos dentro da pasta do projeto dele. Relatório da auditoria publicado: [`docs/auditoria-seguranca-2026-12-09.md`](docs/auditoria-seguranca-2026-12-09.md).

## ⚠️ Aviso de responsabilidade

O PrunkiE é só a interface: um terminal que conecta você aos modelos de IA. **Nós não criamos, não hospedamos e não distribuímos nenhum modelo.** Todo LLM que você usa vem de terceiros: provedores na nuvem (Anthropic, OpenAI, Google), o Ollama, ou arquivos que você escolhe baixar do Hugging Face e de outras fontes.

- **Modelos de terceiros:** cada modelo é responsabilidade de quem o publicou, sob a licença dele. As checagens de modelo descritas acima reduzem o risco, mas nenhuma checagem garante que um arquivo baixado está livre de código malicioso. Baixe modelos só de fontes em que você confia.
- **Uso do app:** você é responsável por como usa o app e os modelos, e pelo código que aprova no modo agente. O desenvolvedor não se responsabiliza pelo uso do app para outros fins nem por danos causados por modelos de terceiros.
- O PrunkiE é fornecido "no estado em que se encontra", sem garantia de nenhum tipo, como diz a [licença MIT](LICENSE).
## Baixar

O instalador para Windows 10/11 (x64) fica na página **Releases** do repositório.

> **O instalador não tem assinatura digital.** Na primeira vez, o Windows SmartScreen pode mostrar "O Windows protegeu o computador". Para seguir, clique em **Mais informações → Executar assim mesmo**. Se preferir não confiar no binário, compile você mesmo a partir deste código (veja abaixo).

## Compilar

Requisitos:
- Windows 10/11 x64;
- Node.js 20+;
- Rust (stable, MSVC);
- Visual Studio 2022 Build Tools (C++);
- [Vulkan SDK](https://vulkan.lunarg.com/);
- LLVM/Clang (para o `bindgen` do llama.cpp).

Os caminhos dessas ferramentas ficam em `src-tauri/.cargo/config.toml`; ajuste para a sua máquina.

```powershell
npm install
npm run tauri dev      # desenvolvimento
npm run tauri build    # instalador em <target-dir>/release/bundle/nsis
```

Arquivos que não vão para o repositório e precisam estar em `src-tauri/resources/` antes do `tauri build`:
- `vulkan-1.dll`: o loader do Vulkan, que vem no Vulkan SDK (`Bin` ou `Runtime`).
- `prunkie-imagem.exe`: o gerador de imagens. Compile `src-tauri/imagem` dentro do ambiente do Visual Studio, com o Ninja no PATH e `_CL_=/MT`, usando `cargo build --release`.

## Apoie o projeto

O PrunkiE é gratuito e de código aberto. Se ele te ajuda, uma doação mantém o desenvolvimento. Obrigado! 💛

👉 **[Opções de doação (carteiras cripto)](https://github.com/ElChefZ/ElChefZ/blob/main/SUPPORT.md)**

## Licença

[MIT](LICENSE). Bibliotecas de terceiros e as licenças delas: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

---

# Notas de desenvolvimento

## Rodar

```powershell
npm install
npm run tauri dev
```

Build instalável: `npm run tauri build`.

Prévia só da interface no navegador, com dados de demonstração: `npm run dev` e abrir http://localhost:1420 (`src/devmock.ts` simula o backend).

## Atalhos

| Atalho | Ação |
|---|---|
| Ctrl+K (ou Ctrl+M) | seletor de modelo e comandos |
| Ctrl+N | nova conversa |
| Ctrl+H / Ctrl+E | histórico / exportar .md |
| Ctrl+P | presets |
| Ctrl+F | busca inteligente |
| Ctrl+L | modelos locais (Ollama) |
| Ctrl+. | configurações |
| Ctrl+, | chaves de API |
| Esc | parar a resposta / fechar painel |
| Enter / Shift+Enter | enviar / nova linha |

## Visual

Grafite quente, texto marfim, acento âmbar `#e8a33d`. JetBrains Mono no conteúdo, IBM Plex Sans na interface (fontes locais).
Assinatura: cada resposta tem um trilho na cor do provedor (Claude terracota, OpenAI verde-água, Gemini azul, Ollama marfim),
e trocar de modelo no meio do chat insere um divisor "agora com …". Tokens de design no topo de `src/styles.css`.

## Estrutura

```
src/                      frontend (Vite + TypeScript, sem framework)
src-tauri/src/
  lib.rs                  inicialização do Tauri e registro de comandos
  commands.rs             comandos IPC: list_providers, list_models, set/delete_api_key, send_message (streaming via Channel)
  keystore.rs             chaves de API no Gerenciador de Credenciais do Windows (crate keyring)
  stream.rs               leitura de SSE / NDJSON linha a linha
  error.rs                AppError, serializado como texto para a UI
  providers/
    mod.rs                trait Provider, ChatRequest, Registry
    anthropic.rs          Claude  (Messages API, SSE)
    openai.rs             OpenAI  (Chat Completions, SSE)
    gemini.rs             Gemini  (streamGenerateContent, SSE)
    ollama.rs             Ollama local em 127.0.0.1:11434 (NDJSON, sem chave)
```

## Adicionar um provedor

1. Novo arquivo em `providers/` implementando `Provider` (`list_models` + `stream_chat`).
2. Nova variante em `ProviderId` e uma linha em `Registry::new()`.

## Troca de modelo e memória (`src/handoff.ts`)

- **Handoff:** ao trocar de modelo no meio da conversa, o modelo anterior escreve um resumo `.md`
  (objetivo, fatos, decisões, o que já foi produzido com código literal, próximo passo, preferências).
  Se ele falhar, o novo modelo resume; se os dois falharem, entra um resumo automático local.
  O arquivo fica em `%APPDATA%\com.elchef.prunkie\handoffs\<conversa>\` e abre pelo "ver resumo .md" no chat.
- O novo modelo recebe no `system`: instruções de continuidade + o resumo, e nas mensagens as últimas
  falas literais. Trocas seguidas mesclam o resumo anterior com as mensagens novas.
- `ChatRequest::normalized()` (Rust) garante formato aceito por todos os provedores (começa pelo usuário,
  alterna papéis, sem mensagens vazias). Teste: `cargo test`.
- **Memória compartilhada:** `%APPDATA%\com.elchef.prunkie\memoria.md`, enviada a todo modelo em toda
  mensagem. Atualizada sozinha a cada troca (fatos duradouros, nunca chaves ou senhas), editável com Ctrl+M,
  e "Aprender desta conversa" força uma atualização.

## Roadmap

1. ✅ Base e arquitetura
2. ✅ Terminal de chat refinado (streaming, markdown, seletor rápido de modelo)
3. ✅ Troca de modelo com resumo `.md` + memória compartilhada (ver abaixo)
4. ✅ Polimento e empacotamento: histórico (Ctrl+H, `%APPDATA%\com.elchef.prunkie\conversations`), exportar .md (Ctrl+E, vai para Downloads),
   configurações (Ctrl+.: tema escuro/claro/sistema, fonte, criatividade, tamanho da resposta, instruções globais, memória automática),
   copiar resposta. Instalador: `npm run tauri build` → `src-tauri\target\release\bundle\nsis\PrunkiE_<versão>_x64-setup.exe`
   (cópia em `instalador\`; instala só para o usuário, sem admin).
5. ✅ Funções inspiradas no Ollama (v1.1.0):
   - **Modelos locais (Ctrl+L):** status do Ollama, lista com tamanho/parâmetros/quantização, baixar com barra de progresso
     e cancelar, apagar com confirmação, sugestões. Rust: `src-tauri/src/local.rs` (`/api/version`, `/api/tags`, `/api/pull`, `/api/delete`).
   - **Presets (Ctrl+P):** modelo + instruções + criatividade com um nome; aparecem no topo do Ctrl+K. Instruções do preset
     somam às instruções globais. Guardados no `localStorage` (`prunkie.presets`).
   - **Busca inteligente (Ctrl+F):** embeddings via Ollama (`nomic-embed-text`), OpenAI ou Gemini, ligados em Configurações.
     Indexa a memória e cada conversa salva em `%APPDATA%\com.elchef.prunkie\embeddings.json` (`src/semantic.ts`).
     Em cada mensagem, até 4 trechos parecidos de outras conversas vão ao modelo em `<related_context>`; a resposta mostra
     "+N trechos relacionados".
6. ✅ Checagem de segurança dos modelos locais (v1.2.0, `src-tauri/src/security.rs`): roda sozinha depois de cada download
   e pelo botão "verificar". Confere versão do Ollama (mínimo 0.17.1, por falhas conhecidas no leitor de GGUF), origem
   (ollama.com / hf.co), integridade SHA-256 de cada arquivo contra o manifesto, formato dos pesos (GGUF/safetensors ok;
   pickle e zip do PyTorch = perigo), texto suspeito no template/system (caracteres invisíveis, instruções escondidas,
   comandos, links, base64) e varredura do Microsoft Defender (`MpCmdRun`, sem remover nada). Modelo com "perigo" só é
   usado depois de "Usar mesmo assim". Fonte desconhecida pede confirmação antes do download. Auditoria do projeto:
   `docs/auditoria-seguranca-2026-12-09.md`.
7. Motor embutido (v1.4.0) — **concluído**: modelos locais sem Ollama nem outro programa. Ver abaixo.

## Motor embutido (v1.4.0)
O provedor **PrunkiE (local)** roda arquivos `.gguf` dentro do próprio app (llama.cpp ligado no executável pelo crate
`llama-cpp-2`), com GPU automática por Vulkan (NVIDIA, AMD e Intel); o que não couber na placa roda no processador.
- **Ctrl+L, aba PrunkiE:** busca no Hugging Face, mostra quais arquivos cabem na placa de vídeo, baixa com retomada,
  confere o SHA-256 publicado e roda a checagem de segurança. Modelos ficam em `%APPDATA%\com.elchef.prunkie\models`.
- **Código:** `src-tauri/src/native/` (`gguf.rs` leitor de cabeçalho, `mod.rs` download e comandos, `engine.rs` o motor:
  uma thread dona do modelo, que reaproveita o que já processou da conversa) e `src-tauri/src/providers/native.rs`.
- **Para compilar** (quem só usa o app não precisa de nada disto): LLVM e Vulkan SDK instalados, mais o CMake do
  Visual Studio Build Tools. Os caminhos e os ajustes do build estão em `src-tauri/.cargo/config.toml`; a pasta de
  compilação fica numa pasta curta fora do projeto (`target-dir` em `src-tauri/.cargo/config.toml`) porque o llama.cpp estoura o limite de 260 caracteres do Windows.
- **Teste de ponta a ponta:** `cargo test engine_live -- --ignored --nocapture` (baixa um modelo de 400 MB e conversa).
- O instalador leva junto o `vulkan-1.dll` (carregador oficial do Vulkan), para o app abrir também em PCs sem driver de GPU.
- Ainda não faz: embeddings para a busca inteligente (continua com Ollama, OpenAI ou Gemini).

## Idiomas (v1.3.0)
Português, inglês e espanhol. Por padrão segue o idioma do Windows; troque em Configurações (Ctrl+.) > Idioma. Textos em `src/i18n.ts` (o português é a chave). O instalador também vem em 3 idiomas, com seletor e a logo.

## Modo TURBO, modo compacto e catálogo por PC (v1.5.0)

- **Modo compacto**: ligado por padrão. Envia a todo modelo as regras da skill `ultra-compact-mode` (respostas curtas, sem enrolação; `EXPANDA` pede resposta completa). Desliga em Configurações.
- **Modo TURBO** (motor embutido): caixa no painel de modelos locais (Ctrl+L) e em Configurações. Deixa o modelo carregado e a placa de vídeo "aquecida" antes da primeira mensagem, lê a conversa em blocos de 2048 tokens, usa todos os núcleos na leitura, deixa só 512 MB de folga na placa (mais camadas na GPU em modelos grandes) e pede prioridade acima do normal ao Windows.
- **Medir ganho neste PC**: roda a mesma pergunta com e sem TURBO e mostra os números. No PC de desenvolvimento (RTX 3060 Ti, Llama 3.2 3B): espera até a resposta começar 1,7 s → 0,18 s; leitura 9,4 mil → 63 mil tokens/s; escrita igual (~125 tokens/s), porque o modelo já cabia inteiro na placa.
- SSD/NVMe só encurta a carga do modelo. A velocidade de escrita depende da placa de vídeo (ou do processador, quando o modelo não cabe nela).
- Teste: `cargo test bench_live -- --ignored --nocapture`.
- **Catálogo por PC**: as sugestões de download são separadas pelo que a máquina aguenta (RAM + placa de vídeo), com selo "roda rápido" (cabe na placa), "roda devagar" (cabe somando placa e RAM) ou "não cabe". É aviso, não bloqueio.
- **Ranking**: botões "mais baixados", "mais curtidos" e "em alta" trazem ao vivo o ranking público do Hugging Face (modelos de conversa em GGUF), cada um com o selo deste PC. Todo download continua passando pela checagem de segurança.

## Logo no app (v1.5.1)

A logo sóbria aparece pequena na barra de título e, desenhada em caracteres (src/glyphlogo.ts), na tela inicial e enquanto o modelo pensa: ela se forma, fica parada e se dissolve, de forma discreta. Com "reduzir movimento" ligado no Windows, fica parada.

## Usar modelo com correções e raciocínio recolhido (v1.5.2)

Quando a checagem reprova um modelo só por causa do template (instrução escondida ou caracteres invisíveis), o relatório mostra o trecho exato e oferece **Usar com correções**: o PrunkiE remove só a frase suspeita e grava o template limpo em `<modelo>.gguf.fix.json`. O arquivo `.gguf` não é alterado e dá para desfazer. Arquivo alterado, formato com código ou vírus continuam bloqueados, sem correção. A checagem não enxerga comportamento treinado nos pesos.


Modelos que raciocinam antes de responder (marcas `<think>`) têm o raciocínio recolhido sob um clique, e ele não volta para o modelo nas mensagens seguintes.

## Barra lateral, imagens na conversa e visão no motor próprio (v1.6.0)

- **Histórico à esquerda**: barra lateral com busca e botão "Nova conversa" (Ctrl+B esconde ou mostra, Ctrl+H vai para a busca).
- **Imagens na conversa**: anexe pelo botão, cole (Ctrl+V) ou arraste. Até 4 por mensagem. Só fica ativo quando o modelo escolhido analisa imagens (Claude, OpenAI, Gemini, modelos de visão do Ollama e do motor PrunkiE).
- **Visão no motor PrunkiE**: modelos marcados com "enxerga imagens" trazem um arquivo de visão (mmproj). O app baixa esse arquivo junto com o modelo, guarda como `<modelo>.gguf.mmproj`, confere o SHA-256 publicado e inclui o resultado no relatório de segurança ("Arquivo de visão"). Testado com `ggml-org/gemma-3-4b-it-GGUF`.
- Modelos baixados antes da 1.6.0 não têm o arquivo de visão: para enxergar imagens, baixe de novo um modelo marcado.

## Ajuste automático, arquivos e skills (v1.7.0)
- **Ajuste automático por modelo**: depois do download (ou no botão "ajustar" em Ctrl+L) o app mede quantas camadas cabem na placa de vídeo e guarda o melhor valor em `<modelo>.gguf.tune.json`. Se a memória de vídeo estiver mais cheia na hora de carregar, volta ao ajuste automático.
- **Arquivos do PrunkiE** (Configurações, Ctrl+.): mostra caminho e tamanho de memória, skills, presets, modelos, conversas e resumos, com um clique para abrir no Explorador. Os presets agora têm cópia em `presets.json`.
- **Skills** (Ctrl+J): instruções prontas em arquivos `.md` na pasta `skills` (ou `nome/SKILL.md`, o formato das skills do Claude), com cabeçalho `name` e `description`. Na conversa, `/nome` liga a skill para qualquer modelo; ela aparece como etiqueta acima da caixa de mensagem e sai no ×. Fica gravada junto com a conversa. Código em `src-tauri/src/skills.rs`.

## Meus arquivos (v1.7.1)
- Tela própria **Meus arquivos** (Ctrl+O, botão no pé da barra lateral): cada pasta com caminho e tamanho, e a lista de cada modelo `.gguf` e de cada skill `.md`. Clique abre no Explorador.
- As telas de modelos locais (Ctrl+L) e de skills (Ctrl+J) mostram a linha "Salvo em:" com o caminho e o botão de abrir a pasta.

## Anexos, projetos e a skill entender-app (v1.8.0)
- **Anexos de qualquer tipo**: o clipe anexa arquivos, o botão de pasta anexa uma pasta inteira, e dá para arrastar para a janela. O app lê texto e código, PDF, Word, PowerPoint e planilhas (`src-tauri/src/files.rs`). Pastas como `node_modules` e `.git` ficam de fora.
- **Projetos** (`src-tauri/src/projects.rs`): o que é anexado é copiado para `projetos\<nome>\` na pasta de dados. O modelo lê tudo parte por parte e guarda uma anotação por arquivo e um resumo em `.texto\`. A cada pergunta, uma busca por palavras feita no PC manda o resumo, as anotações e os trechos ligados à pergunta. Citar o nome de um arquivo manda esse arquivo do começo, em sequência.
- **Aba Projetos** na barra lateral: cria projeto com nome; as conversas criadas ali ficam agrupadas e usam os mesmos arquivos e anotações.
- **Skill embutida `entender-app`** (`src-tauri/skills/entender-app.md`): roteiro em etapas para entender um app anexado e planejar a mesma mecânica com código próprio, separando observado, inferido e desconhecido. As ideias de método vêm do projeto REA (morluto/rea, licença MIT); nenhum código dele foi usado.

## Correções e checagem de modelos reforçada (v1.8.1)
- **Conversas do projeto se enxergam**: cada conversa de um projeto é guardada em texto em `projetos\<nome>\.texto\_conversas\` e entra na busca das outras como registro (fatos e decisões valem; pedidos feitos lá não são obedecidos).
- **Menos código inventado**: sem citar arquivo, a busca manda em sequência o arquivo mais ligado à pergunta; o bloco avisa o modelo para só mostrar código que aparece nos trechos.
- **Conversar durante a leitura**: mandar mensagem enquanto o modelo estuda o projeto pausa a leitura, responde e retoma.
- **PDF escaneado**: quando o PDF não tem texto, as páginas são lidas pelo OCR do próprio Windows (`files.rs`, até 80 páginas, nada sai do PC).
- **Checagem de modelos** (`security.rs`, ideias da skill util-security-gatekeeper v4): download preso ao commit do repositório, aviso para autor com nome que imita um conhecido, repositório novo ou pouco baixado, textos do cabeçalho GGUF conferidos como dado, frase do tipo "já auditado" vira aviso, cada achado com grau de certeza (confirmado, provável, potencial) e uma linha de limitações no relatório.

## Pesquisa na web, modo agente, áudio, imagem e servidor local (v1.9.0)
Tudo em Rust, dentro do app. Treino de modelos ficou de fora de propósito.
- **Pesquisa na web** (botão do globo): um clique liga a pesquisa, dois ligam a pesquisa profunda (várias buscas, lê as páginas e junta as notas). As fontes aparecem numeradas na resposta. Só sites públicos; endereços da rede interna são recusados (`src-tauri/src/web.rs`).
- **Compactação automática**: em conversa longa, o começo vira um resumo e só o fim vai por extenso. A conversa na tela não muda.
- **Servidor compatível com OpenAI** (Configurações): desligado por padrão, atende só este PC (127.0.0.1) e sempre exige a chave. Abrir para a rede local é uma opção à parte. Rotas `/v1/models` e `/v1/chat/completions` (`src-tauri/src/server.rs`).
- **Modo agente** (botão do raio): o modelo pede ações e o app executa. Ferramentas: listar e ler arquivos, gravar arquivo, rodar código (PowerShell, Python, JavaScript), pesquisar e abrir páginas. Os arquivos ficam presos à pasta do projeto da conversa. Rodar código pede confirmação na tela a cada vez (gravar arquivo deixou de pedir na v1.11.0), mostrando o conteúdo inteiro; não existe "permitir sempre". Atenção: código aprovado roda com as permissões do usuário do Windows (`src-tauri/src/agent.rs`).
- **Áudio**: botão "ouvir" em cada resposta, com as vozes do próprio Windows (`src-tauri/src/speech.rs`); se não houver voz na língua do app, o app avisa e usa a que existe. Para o modelo ouvir, anexe um áudio ou grave pelo microfone com um modelo marcado "ouve áudio" (Voxtral Mini no catálogo). Até 5 minutos por áudio.
- **Gerar imagem** (botão do quadro): descreva a imagem e ela é feita neste PC com Stable Diffusion 1.5 (512 pixels). O cálculo roda num programa à parte, `prunkie-imagem.exe` (`src-tauri/imagem`, também Rust, sobre stable-diffusion.cpp com Vulkan), porque o motor de imagem e o de texto não podem morar no mesmo executável. O modelo de texto sai da memória da placa enquanto a imagem é feita.
- **Fora desta versão**: gerar vídeo e gerar música. Os modelos abertos que fazem isso com qualidade pedem bem mais que 8 GB de placa de vídeo ou não têm motor em Rust/C++ pronto para embutir.

Compilar o gerador de imagens (só quando ele mudar): dentro do ambiente do Visual Studio, com o Ninja no PATH e `_CL_=/MT`, rode `cargo build --release` em `src-tauri/imagem` e copie o resultado para `src-tauri/resources/prunkie-imagem.exe`.

## Arquivos salvos sozinhos no projeto (v1.11.0)
- **Salvar é o padrão.** Quando a resposta traz um bloco de código com nome de arquivo (```` ```html limpezas.html ````, o nome em negrito logo antes, ou um comentário na 1ª linha), o app grava o arquivo na pasta do projeto da conversa (`projetos\<nome>`), sem a pessoa copiar nada e sem depender de o modelo saber chamar ferramenta. Funciona com modelo local pequeno, com ou sem modo agente. Página HTML completa sem nome vira o `.html` citado no pedido, ou `index.html`.
- **Conversa sem projeto:** o app cria um projeto com o nome do arquivo principal (`limpezas.html` → projeto `limpezas`), ou com o título da conversa sem pontos, na primeira vez que salva.
- **Nada se perde:** substituir um arquivo guarda a versão anterior em `projetos\<nome>\.versoes\` (a busca do projeto ignora essa pasta). Conteúdo igual não é regravado.
- **O modelo é avisado** (bloco `<files>` no prompt de sistema) de que o app salva por ele, para não mandar copiar e colar nem dizer que não tem acesso.
- **Não vira arquivo:** comando de terminal, trecho para encaixar ("no seu index.html, adicione:"), exemplo sem nome, resposta cortada no meio do bloco.
- **Segurança:** nomes vindos do modelo são tratados como hostis (sem `..`, caminho absoluto, `:` ou começar com `-`/`.`), conferidos no Rust também; tudo fica dentro de `projetos`. No modo agente, `write_file` grava sem confirmar (com a mesma cópia da versão anterior); rodar código continua pedindo confirmação a cada vez. Código: `src/autosave.ts`, `agent.rs` (`save`, `project_save_files`).

## Conversa por voz (v1.10.0)

O botão do microfone liga a conversa de mãos livres: o PrunkiE escuta, percebe quando você parou de falar, transcreve, responde e lê a resposta em voz alta, e volta a escutar. Falar por cima da resposta interrompe a leitura. Clicar de novo no microfone (ou no aviso "ouvindo") desliga.

- **Tudo neste PC.** A escuta usa o Whisper small e a fala usa o Supertonic 3, os dois no processador (pelo sherpa-onnx, dentro do próprio executável em Rust). O modelo de texto continua na placa de vídeo, sem troca de modelo a cada fala.
- **Download único.** Na primeira vez o app oferece baixar os dois pacotes (cerca de 500 MB) do Hugging Face, com a versão fixada e cada arquivo conferido pela assinatura. Depois funciona sem internet.
- **Vozes.** Cinco femininas e cinco masculinas, falando português, inglês e espanhol sem sotaque estrangeiro. A escolha fica em Configurações, em "Voz e conversa por voz", com botão de teste. O botão "ouvir" das respostas usa a mesma voz. Sem os pacotes, a leitura cai nas vozes do Windows.
- **Língua da fala.** Por padrão o reconhecimento espera português; dá para trocar para inglês, espanhol ou detecção automática.
