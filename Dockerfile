# Scenar in one container: the site and the shared stories, served by
# scenar-server on port 4010. Stories in the volume /data.
#   docker build -t scenar . && docker run -p 127.0.0.1:4010:4010 -v ./data:/data scenar
FROM rust:1 AS build
RUN rustup target add wasm32-unknown-unknown \
 && curl -sSfL "https://github.com/trunk-rs/trunk/releases/download/v0.21.14/trunk-$(uname -m)-unknown-linux-gnu.tar.gz" \
    | tar -xz -C /usr/local/bin
WORKDIR /src
COPY . .
RUN trunk build --release && cargo build --release -p scenar-server

FROM debian:stable-slim
COPY --from=build /src/target/release/scenar-server /usr/local/bin/
COPY --from=build /src/dist /site
ENV SCENAR_SITE=/site SCENAR_DATA=/data SCENAR_HOST=0.0.0.0 SCENAR_PORT=4010
EXPOSE 4010
USER 1000:1000
CMD ["scenar-server"]
