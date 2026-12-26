import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.PrintStream;
import java.lang.management.*;

// No sockets or attach service. Use the original stderr pipe, outside Log4j.
public final class CampfireMetrics {
    public static void premain(String unused) {
        try {
            Thread t = new Thread(CampfireMetrics::sample, "Campfire metrics");
            t.setDaemon(true);
            t.start();
        } catch (Throwable ignored) {
            // Diagnostics must not prevent a server start.
        }
    }

    private static void sample() {
        try {
            PrintStream pipe = new PrintStream(new FileOutputStream(FileDescriptor.err), true, "UTF-8");
            MemoryMXBean memory = ManagementFactory.getMemoryMXBean();
            ThreadMXBean threads = ManagementFactory.getThreadMXBean();
            long previous = -1;
            while (!pipe.checkError()) {
                MemoryUsage heap = memory.getHeapMemoryUsage();
                long count = 0, millis = 0;
                for (GarbageCollectorMXBean gc : ManagementFactory.getGarbageCollectorMXBeans()) {
                    count += Math.max(0, gc.getCollectionCount());
                    millis += Math.max(0, gc.getCollectionTime());
                }
                pipe.println("@campfire-jvm " + heap.getUsed() + " " + heap.getCommitted()
                    + " " + heap.getMax() + " " + memory.getNonHeapMemoryUsage().getUsed()
                    + " " + threads.getThreadCount() + " " + count + " " + millis
                    + " " + (previous < 0 ? 0 : millis - previous));
                previous = millis;
                Thread.sleep(5000);
            }
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt();
        } catch (Throwable ignored) {
            // The panel expires stale samples.
        }
    }
}
