import java.io.*;
import javax.microedition.io.*;
import javax.microedition.midlet.MIDlet;

/** HttpConnection against a test server (see http_connection_works in fixtures.rs). */
public class HttpTest extends MIDlet implements Runnable {
    static String readAll(InputStream in) throws IOException {
        StringBuffer sb = new StringBuffer();
        int c;
        while ((c = in.read()) >= 0) sb.append((char) c);
        return sb.toString();
    }
    protected void startApp() { new Thread(this).start(); }
    public void run() {
        String base = "http://127.0.0.1:" + getAppProperty("Port");
        try {
            HttpConnection c = (HttpConnection) Connector.open(base + "/hello?x=1&y=2#frag");
            System.out.println("host " + c.getHost() + " port " + c.getPort() + " file " + c.getFile() + " query " + c.getQuery() + " ref " + c.getRef());
            System.out.println("code " + c.getResponseCode() + " " + c.getResponseMessage() + " type " + c.getType() + " len " + c.getLength() + " lm " + c.getLastModified());
            System.out.println("body " + readAll(c.openInputStream()));
            c.close();
            c = (HttpConnection) Connector.open(base + "/chunked");
            String b = readAll(c.openInputStream());
            System.out.println("chunked " + b.length() + " " + b.substring(0, 8) + " key0 " + c.getHeaderFieldKey(0));
            c.close();
            c = (HttpConnection) Connector.open(base + "/echo");
            c.setRequestMethod(HttpConnection.POST);
            c.setRequestProperty("User-Agent", "Test/1.0");
            OutputStream o = c.openOutputStream();
            o.write("payload=42".getBytes());
            System.out.println("post " + c.getResponseCode() + " " + readAll(c.openInputStream()));
            c.close();
            c = (HttpConnection) Connector.open(base + "/missing");
            System.out.println("404 " + c.getResponseCode() + " " + c.getResponseMessage() + " body '" + readAll(c.openInputStream()) + "'");
            c.close();
            c = (HttpConnection) Connector.open(base + "/hello");
            c.setRequestMethod(HttpConnection.HEAD);
            System.out.println("head " + c.getResponseCode() + " len " + c.getLength() + " body '" + readAll(c.openInputStream()) + "'");
            try { c.setRequestMethod(HttpConnection.GET); } catch (IOException e) { System.out.println("late setRequestMethod: " + e.getMessage()); }
            c.close();
            try { Connector.open("https://example.com/"); } catch (IOException e) { System.out.println("https: " + e.getClass().getName()); }
            try { ((HttpConnection) Connector.open("http://127.0.0.1:1/")).getResponseCode(); } catch (IOException e) { System.out.println("refused: " + e.getClass().getName()); }
        } catch (Exception e) {
            System.out.println("error " + e);
        }
        System.out.println("done");
    }
    protected void pauseApp() {}
    protected void destroyApp(boolean u) {}
}
