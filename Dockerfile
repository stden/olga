FROM node:26-alpine
WORKDIR /srv/olga
COPY package.json package-lock.json ./
RUN npm ci --omit=dev --ignore-scripts --no-audit --no-fund
COPY mcp-server ./mcp-server
USER node
ENV NODE_ENV=production \
    HOST=127.0.0.1 \
    PORT=8250 \
    PUBLIC_URL=http://osancara.com
CMD ["node", "/srv/olga/mcp-server/server.mjs"]
