use tokio::net::TcpListener;
use simple_redis::db::Db; // 引用我们定义的数据库模块
use simple_redis::connection::Connection; // 引用网络模块

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. 初始化数据库 (内部包含了一个 Arc<Mutex<...>>)
    let db = Db::new();

    let listener = TcpListener::bind("127.0.0.1:6379").await?;
    println!("Simple-Redis Server listening on 127.0.0.1:6379");

    loop {
        let (socket, _) = listener.accept().await?;
        let db = db.clone();

        tokio::spawn(async move {
            let mut conn = Connection::new(socket);
            
            // 循环处理该连接的每一条指令
            loop {
                // 读取指令，如果返回 None 表示连接关闭
                let command_line = match conn.read_command().await {
                    Ok(Some(cmd)) => cmd,
                    Ok(None) => break, // 客户端断开
                    Err(e) => {
                        eprintln!("Error reading command: {}", e);
                        break;
                    }
                };

                // 解析指令并执行
                let response = handle_command(command_line, &db);
                
                // 发送响应
                if let Err(e) = conn.write_frame(&response).await {
                    eprintln!("Error writing response: {}", e);
                    break;
                }
            }
        });
    }
}

// 业务逻辑分发器
fn handle_command(cmd: String, db: &Db) -> String {
    let parts: Vec<&str> = cmd.trim().split_whitespace().collect();

    match parts.as_slice() {
        ["SET", key, value] => {
            db.set(key.to_string(), value.to_string());
            "OK\n".to_string()
        }
        ["GET", key] => {
            match db.get(key) {
                Some(val) => format!("{}\n", val),
                None => "(nil)\n".to_string(),
            }
        }
        ["EXPIRE", key, ms] => {
             match ms.parse::<u64>() {
                Ok(duration) => {
                    let success = db.expire(key, duration);
                    if success { "1\n".to_string() } else { "0\n".to_string() }
                }
                Err(_) => "ERROR: invalid expire time\n".to_string(),
            }
        }

        ["DEL", key] => {
            if db.del(key) { "1\n".to_string() } else { "0\n".to_string() }
        }
        ["EXISTS", key] => {
            if db.exists(key) { "1\n".to_string() } else { "0\n".to_string() }
        }
        ["DBSIZE"] => {
            let size = db.dbsize();
            format!("{}\n", size) // 返回数字
        }

        // 新增 SAVE 命令
        ["SAVE"] => {
            db.save();
            "OK\n".to_string()
        }
        _ => "ERROR: Unknown Command\n".to_string(),
    }
}