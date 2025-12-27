use tokio::net::TcpStream;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use std::io;

pub struct Connection {
    // 使用 BufReader 包装 TcpStream 提高读取性能
    stream: BufReader<TcpStream>,
}

impl Connection {
    pub fn new(socket: TcpStream) -> Connection {
        Connection {
            stream: BufReader::new(socket),
        }
    }

    // 读取一行命令
    pub async fn read_command(&mut self) -> io::Result<Option<String>> {
        let mut line = String::new();
        let n = self.stream.read_line(&mut line).await?;
        
        if n == 0 {
            return Ok(None); // EOF
        }
        
        Ok(Some(line))
    }

    // 发送响应
    pub async fn write_frame(&mut self, response: &str) -> io::Result<()> {
        self.stream.write_all(response.as_bytes()).await?;
        self.stream.flush().await?;
        Ok(())
    }
}