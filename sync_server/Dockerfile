# Small multi-arch image (amd64, arm64 and armv7 - Raspberry Pi works).
FROM node:22-alpine

WORKDIR /app
COPY package.json server.js ./
COPY dashboard ./dashboard

ENV NODE_ENV=production \
    PORT=8787 \
    DATA_DIR=/data

RUN mkdir -p /data && chown node:node /data
USER node

VOLUME ["/data"]
EXPOSE 8787

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
  CMD wget -qO- "http://127.0.0.1:${PORT}/api/health" >/dev/null || exit 1

CMD ["node", "server.js"]
