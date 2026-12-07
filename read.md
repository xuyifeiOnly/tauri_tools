# 本地打包安装
```bash
./scripts/app_install.sh --open
```
# 缓存清理
```bash
cargo clean --manifest-path src-tauri/Cargo.toml
```

# 线上自动打包流程
![](./images/image.tiff)


## windows部署
```bash
# 查看隧道账号
sudo grep -nEi '^[[:space:]]*(Match|AllowUsers|AllowTcpForwarding|PermitListen|DisableForwarding)' \
  /etc/ssh/sshd_config /etc/ssh/sshd_config.d/*.conf 2>/dev/null
```

## 配置文件
```bash
/opt/1panel/apps/openresty/openresty/conf/default/00.default.conf
```


# 注意点
- 隧道账号需要管理员提供，不能随便写，和服务器的保持一致
-

# nginx配置
```bash
location ^~ /my_mac/ {
    proxy_pass http://127.0.0.1:18790;   # 不带尾斜杠
    proxy_set_header Host $http_host;  # 保留公网域名及端口，避免创建分享时 Origin 校验返回 403
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Real-IP $remote_addr;
}
```
