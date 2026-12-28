# Administração da wiki

## Primeiro acesso

Na primeira inicialização, a wiki cria uma conta com o papel de proprietário. A variável `WIKI_OWNER` define o nome dessa conta e usa `owner` por padrão. Abra o link de entrada exibido no log da instalação, informe seu e-mail e escolha uma senha. Guarde o link em sigilo. Reiniciar a wiki normalmente preserva a conta e a senha.

## Recursos e IA

Entre como proprietário e abra **Administração → Recursos e IA**. Selecione **Ativo**, **Inativo** ou **Padrão** para cada recurso. Clique em **Salvar alterações**. As novas requisições já usam os valores salvos. Atualize as outras abas para renovar os botões.

| Recurso | Variável de ambiente | O que acontece quando ativo |
|---|---|---|
| Leitura anônima | `WIKI_ANONYMOUS_ENABLED` | Visitantes leem páginas publicadas, usam a busca e o grafo e podem consultar o feed e o mapa do site. Pastas restritas continuam privadas. |
| MCP | `WIKI_MCP_ENABLED` | Agentes externos usam `/mcp` com tokens individuais criados em **Acesso**. |
| Assistente de IA | `WIKI_CHAT_ENABLED` | Pessoas autenticadas com permissão para propor mudanças podem conversar e preparar rascunhos. |

**Padrão** volta a seguir o ambiente do servidor. As variáveis aceitam `true` ou `1` e `false` ou `0`. Reinicie o servidor após alterar o ambiente. Uma wiki nova começa privada, com MCP ligado e chat disponível quando existe um modelo configurado. **Acesso → Visitantes** controla a mesma preferência de leitura anônima.

## Escolher o modelo

1. Ative o assistente. Escolha Ollama, OpenAI, Claude ou Gemini e informe o nome exato de um modelo disponível no provedor.
2. Ajuste o limite de saída por resposta e o tempo máximo de espera. No Ollama também é possível ajustar a temperatura. Ao organizar páginas, a wiki usa temperatura zero.
3. Para um serviço em nuvem, confirme se o provedor pode receber as perguntas e o conteúdo das páginas. O serviço pode cobrar pelo uso.
4. Salve. Para voltar à lista de modelos e credenciais do ambiente, selecione **Padrão da instalação** no provedor.

## Cadastrar ou trocar uma chave

Antes do primeiro cadastro, gere uma chave mestra com `openssl rand -base64 32`. Defina o resultado em `WIKI_AI_MASTER_KEY` no ambiente do servidor. Guarde uma cópia protegida fora do banco e use o mesmo valor em todas as réplicas. Reinicie a wiki. Use HTTPS para administrar remotamente.

Digite a chave do provedor em **Nova chave de API** e salve. A wiki grava a credencial criptografada e exibe apenas seu estado. Deixe o campo vazio para manter a chave ou preencha uma nova para substituí-la. Marque **Remover a chave armazenada ao salvar** para excluí-la. Se não houver uma chave do provedor no ambiente, desligue o chat na mesma operação.

Se a chave mestra mudar, restaure a original ou cadastre novamente as credenciais dos provedores. Na demonstração iniciada por `tools/assistant-example.sh`, a chave mestra local fica em `data/assistant/example-master.key` quando o ambiente não fornece uma.
