import java.io.*;import java.net.*;
public class Stub {
 public static void main(String[] args)throws Exception{
 try(var s=new ServerSocket(35868,1,InetAddress.getByName("127.0.0.1"));var in=new BufferedReader(new InputStreamReader(System.in))){
 System.out.println("[Server thread/INFO] [minecraft/DedicatedServer]: Done (0.25s)! For help, type help");
 for(String c;(c=in.readLine())!=null;){
 if(c.equals("stop"))break;
 System.out.println("[Server thread/INFO]: "+(c.equals("save-all flush")?"Saved the game":c));
 }
 }
 }
}
