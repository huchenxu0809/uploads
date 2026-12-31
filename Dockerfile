# ---- 构建 ----
FROM rust:1-slim AS build
WORKDIR /app
COPY . .
RUN cargo build --release

# ---- 运行 ----
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/uploads /usr/local/bin/uploads

ENV LISTEN_ADDR=0.0.0.0:18080 \
    DATA_DIR=/data
VOLUME /data
EXPOSE 18080
CMD ["uploads"]
