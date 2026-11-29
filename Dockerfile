FROM rust:1.82-slim AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/re-attendance /usr/local/bin/re-attendance
RUN mkdir -p /data
ENV PORT=5000
ENV EXCEL_PATH=/data/attendance.xlsx
EXPOSE 5000
CMD ["re-attendance"]
