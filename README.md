# uploads — 视频活码管理系统

管理后台上传视频 → 生成**活码**（二维码指向固定短链 `/v/{code}`）→ 以后随时替换视频，**二维码不变**，微信扫码永远看到最新视频。

## 功能

- 上传视频（mp4 / m4v / mov / webm / ogv / mkv），自动生成 8 位随机活码
- 后台在线预览二维码、下载二维码 PNG（490×490，可直接打印）
- 「替换视频」：换文件不换码，旧文件自动清理，扫码次数继续累计
- 扫码进入 H5 播放页（`<video>` 标签，兼容微信内置浏览器 iOS/Android），支持 Range 分段播放、扫码次数统计
- 单管理密码登录，会话 7 天有效
- 单二进制 + SQLite + 本地磁盘，无外部依赖

## 本地运行

```bash
ADMIN_PASSWORD=你的密码 cargo run
# 默认监听 0.0.0.0:18080，数据在 ./data/
# 浏览器打开 http://localhost:18080/admin
```

## 环境变量

| 变量 | 默认 | 说明 |
|---|---|---|
| `LISTEN_ADDR` | `0.0.0.0:18080` | 监听地址 |
| `ADMIN_PASSWORD` | 随机生成（启动日志打印） | 管理后台登录密码，**生产必设** |
| `BASE_URL` | 从请求 Host 推导 | 活码的对外地址，如 `https://qr.example.com`，**生产建议显式设置**（结尾不带 `/`） |
| `DATA_DIR` | `./data` | 数据目录（SQLite + 视频文件） |
| `UPLOAD_MAX_MB` | `1024` | 单文件上传上限（MB） |

`BASE_URL` 未设置时按 `X-Forwarded-Proto` / `X-Forwarded-Host` / `Host` 请求头推导，反代需转发这些头。

## 部署（Docker）

```bash
docker build -t uploads .
docker run -d --name uploads --restart always \
  -p 18080:18080 \
  -v /opt/uploads-data:/data \
  -e ADMIN_PASSWORD=换成强密码 \
  -e BASE_URL=https://你的域名 \
  -e UPLOAD_MAX_MB=2048 \
  uploads
```

### Nginx 反代（微信扫码必须 HTTPS）

```nginx
server {
    listen 443 ssl;
    server_name qr.example.com;
    # ssl_certificate ...; ssl_certificate_key ...;

    client_max_body_size 2048m;          # 与 UPLOAD_MAX_MB 对应

    location / {
        proxy_pass http://127.0.0.1:18080;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header X-Forwarded-Host $host;
        proxy_http_version 1.1;
        proxy_read_timeout 300s;         # 大文件上传
        proxy_request_buffering off;     # 流式转发上传
    }
}
```

## 路由一览

| 路由 | 说明 |
|---|---|
| `GET /admin` | 管理后台（未登录跳登录页） |
| `POST /admin/videos` | 上传视频（multipart：`title` + `file`） |
| `POST /admin/videos/{id}/replace` | 替换视频文件（活码不变） |
| `POST /admin/videos/{id}/rename` | 改标题 |
| `POST /admin/videos/{id}/delete` | 删除（二维码立即失效） |
| `GET /admin/videos/{id}/qr` | 下载二维码 PNG（`?inline=1` 内嵌预览） |
| `GET /v/{code}` | 扫码入口 H5 播放页 |
| `GET /media/{file}` | 视频文件（支持 Range） |
| `GET /healthz` | 健康检查 |

## 微信扫码说明

- 不依赖公众号/JS-SDK，扫码直接在微信内置浏览器打开 H5 页播放，无需域名验证。
- 未认证/未备案域名在部分微信版本可能先弹「非微信官方网页，继续访问」确认页，属正常现象。
- 播放兼容性最好的格式是 **H.264 + AAC 的 mp4**；mov（iPhone 直出）、webm 也能播，但建议上传前统一转 mp4，例如：
  `ffmpeg -i in.mov -c:v libx264 -c:a aac -movflags +faststart out.mp4`
  （`+faststart` 把索引移到文件头，显著加快首帧。）

## 数据备份

`DATA_DIR` 下 `uploads.db`（元数据，WAL 模式）+ `videos/`（视频文件）整体拷贝即可。恢复 = 放回同结构目录重启。
