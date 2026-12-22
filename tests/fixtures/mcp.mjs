import { createServer } from 'node:http';
import { createMcpHttpHandler } from '../../mcp-server/server.mjs';

const server = createServer(createMcpHttpHandler());
server.listen(0, '127.0.0.1', () => console.log(server.address().port));
