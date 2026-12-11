# Relatório de Auditoria de Segurança — PrunkiE

**Data**: 2026-12-09
**Escopo**: código do app (src/, src-tauri/src/, configs Tauri, capabilities), build `dist/`, instalador `PrunkiE_1.1.1_x64-setup.exe`. Inclui a nova checagem de segurança de modelos (`security.rs`).
**Modo**: Read-only (exceto uma validação extra no código novo da checagem de modelos, feita durante a implementação; ver achado I-1)
**Ferramentas usadas**: grep com os padrões de segredo da skill, `npm audit --omit=dev`, `Get-AuthenticodeSignature`, `cargo test`, revisão manual
**Limitações**: sem git no projeto (nenhum histórico para analisar); gitleaks, trufflehog, semgrep, cargo-audit e osv-scanner não estão instalados, então as dependências Rust não foram checadas contra CVEs; nada foi testado contra provedores reais (sem chaves salvas e sem Ollama no PC); não há backend nem deploy web.

## Scorecard Executivo

| Categoria                  | Status | Críticos | High | Medium | Low |
|----------------------------|--------|----------|------|--------|-----|
| Secrets & Credentials      | OK     | 0        | 0    | 0      | 0   |
| Access Control / Auth      | N/A (app local, sem contas) | 0 | 0 | 0 | 0 |
| Business Logic             | N/A    | 0        | 0    | 0      | 0   |
| Privacy & Dados Pessoais   | OK com aviso | 0  | 0    | 0      | 1   |
| Frontend / Builds          | OK com ressalva | 0 | 0  | 0      | 1   |
| Supply Chain               | Parcial | 0       | 0    | 0      | 0   |
| Infra / Desktop            | OK com ressalva | 0 | 0  | 0      | 1   |
| IA / LLM                   | OK com ressalva | 0 | 0  | 0      | 1   |

**Veredito Final**: GO com restrições
**Justificativa**: nenhuma credencial exposta e nenhuma falha crítica ou alta. Os pontos abertos são de baixo impacto para uso pessoal; para distribuir a outras pessoas, assinar o instalador e corrigir a navegação por links.

## O que está bem (verificado)

- Chaves de API ficam no Gerenciador de Credenciais do Windows (`keyring`), nunca em arquivo ou `localStorage`. Vão no header (`x-api-key`, `x-goog-api-key`, `Authorization`), não na URL.
- Nenhum segredo no código, no `dist/` ou no README (os acertos do grep eram nomes de parâmetro como `api_key`).
- CSP restrita: `default-src 'self' ipc: http://ipc.localhost`. Bloqueia scripts e imagens remotas, o que impede vazar dados por imagem em markdown gerada por prompt injection.
- Markdown do modelo passa por DOMPurify antes de ir para a tela.
- Capabilities do Tauri mínimas (só controles da janela).
- IDs de conversa e nomes de arquivo exportado são limpos antes de virar caminho (sem path traversal).
- Sem source maps no build; o simulador de prévia (`devmock.ts`) não entra no build de produção.
- `npm audit`: 0 vulnerabilidades nas dependências de produção. Lockfiles presentes (`package-lock.json`, `Cargo.lock`).

## Achados (ordenados por severidade)

### [LOW] Link no resumo .md pode trocar a janela do app por um site externo
- **Status**: Provável (lido no código, não testado no app)
- **Localização**: `src/main.ts`, `openHandoff()` (`handoff-body.innerHTML = renderMarkdown(...)`)
- **Evidência**: o clique em links é interceptado só dentro do chat (`transcript`). O painel do resumo de troca de modelo não intercepta.
- **Impacto**: um resumo escrito pelo modelo (que pode ter sido influenciado por conteúdo malicioso) com um link faz a janela do PrunkiE abrir um site externo dentro do app. O site externo não ganha acesso aos comandos do app (as capabilities valem só para a origem local), mas pode imitar a interface.
- **Contraprova considerada**: DOMPurify mantém `<a href>` http(s), por isso o link continua clicável.
- **Remediação**: mover o interceptador de cliques de `transcript` para `document`, cobrindo todos os painéis.
- **Referências**: CWE-601, OWASP LLM05 (Improper Output Handling)

### [LOW] Memória compartilhada pode ser "envenenada" por uma conversa
- **Status**: Potencial
- **Localização**: `updateMemory()` e `<shared_memory>` em `handoff.ts`; busca inteligente (`<related_context>`)
- **Impacto**: um texto colado na conversa com instruções escondidas pode ser gravado na memória pelo modelo e passar a influenciar todos os modelos depois. Não há ferramentas nem ações automáticas no app, então o efeito fica limitado a respostas manipuladas.
- **Remediação**: o usuário já pode revisar e editar a memória (Ctrl+M). Opcional: aplicar à memória a mesma varredura de texto suspeito da checagem de modelos (caracteres invisíveis, "ignore previous instructions").
- **Referências**: OWASP LLM01 (Prompt Injection), LLM04

### [LOW] Instalador sem assinatura digital
- **Status**: Confirmada (`Get-AuthenticodeSignature` → `NotSigned`)
- **Impacto**: o Windows SmartScreen avisa ao instalar, e quem recebe o arquivo não tem como confirmar que ele não foi alterado no caminho. Para uso só no seu PC, o risco é baixo; para distribuir, sobe para Medium.
- **Remediação**: assinar com um certificado de code signing (ou Azure Trusted Signing) configurado em `bundle.windows` do `tauri.conf.json`.
- **Referências**: CWE-494

### [LOW] Envio de conversas para o provedor de embeddings
- **Status**: Confirmada (por design, opcional)
- **Impacto**: com a busca inteligente ligada em OpenAI ou Gemini, "Reindexar tudo" envia todo o histórico e a memória para esse provedor. Com Ollama, nada sai do PC.
- **Remediação**: deixar isso escrito na própria opção em Configurações e recomendar Ollama para dados sensíveis.
- **Referências**: LGPD art. 6º (necessidade, transparência)

### [INFO] I-1 — Validação do digest no manifesto (corrigido durante a implementação)
- A checagem de modelos agora só aceita `sha256:<64 hex>` antes de montar o caminho do arquivo, para um manifesto adulterado não apontar para fora da pasta `blobs`. Revalidado com `cargo test`.

### [INFO] Dependências Rust não auditadas
- `cargo-audit` não está instalado. Recomendado: `cargo install cargo-audit --locked` e rodar `cargo audit` em `src-tauri` antes de cada versão.

## Caminhos de Ataque Combinados
1. Modelo baixado de fonte desconhecida com template malicioso → instruções escondidas entram em toda conversa → memória compartilhada grava a instrução → todos os modelos passam a obedecer. Agora barrado no primeiro passo pela checagem de modelos (template com instrução escondida = "perigo", uso bloqueado até confirmação).
2. Resumo de troca com link → clique abre site imitando o PrunkiE → usuário digita a chave de API no site falso. Barrado ao corrigir o achado de links.

## Top 5 Recomendações Prioritárias
1. Interceptar cliques em links em todo o app, não só no chat.
2. Assinar o instalador antes de compartilhar com outras pessoas.
3. Instalar e rodar `cargo audit` a cada versão.
4. Avisar na opção de busca inteligente que OpenAI/Gemini recebem o histórico.
5. Manter o Ollama em 0.17.1 ou mais novo (o app já avisa).

## Checklist de Liberação
- [x] Nenhum secret encontrado no código, build ou instalador
- [x] Chaves no cofre do sistema, nunca no frontend
- [x] Nenhum secret em variáveis públicas ou bundles
- [x] Links externos bloqueados em todos os painéis (v1.2.1: interceptador global + bloqueio de navegação no Rust)
- [ ] Instalador assinado (necessário só para distribuir)
- [x] Dependências npm sem CVE conhecido · [x] Dependências Rust auditadas (cargo audit: 0 vulnerabilidades; aviso: chrono sem manutenção, dependência indireta)
- [x] Sem source maps e sem simulador de prévia no build de produção

## Correções aplicadas (v1.2.1, 2026-12-09, autorizadas pelo ElChef)
- **Links:** cliques em qualquer link do app só copiam o endereço; além disso, o Rust recusa qualquer navegação da janela para fora do app (plugin 
av-guard em lib.rs). Testado: o clique no painel do resumo não troca a página.
- **Memória:** caracteres invisíveis e tags que imitam blocos do sistema são removidos antes de enviar a memória e os trechos relacionados; uma atualização automática com instrução escondida é descartada com aviso (
eutralize/suspicious em handoff.ts).
- **Privacidade:** a opção de busca inteligente diz claramente quando o texto vai para a OpenAI ou o Google.
- **Rust:** cargo audit sem vulnerabilidades.
- **Instalador:** continua sem assinatura; resolver exige certificado (ver orientação enviada ao ElChef). Não é possível nem correto contornar o SmartScreen sem assinatura.