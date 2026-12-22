package de.duecki.calibraw;

import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.RouteInfo;
import android.os.Build;
import java.net.Inet4Address;

/** The camera AP can coexist with Android's default mobile-data network.
 * https://developer.android.com/reference/android/net/ConnectivityManager */
public final class CameraNetwork {
    public final Network network;
    public final String address;
    public final String gateway;
    public final boolean validated;

    private CameraNetwork(Network network, String address, String gateway, boolean validated) {
        this.network = network;
        this.address = address;
        this.gateway = gateway;
        this.validated = validated;
    }

    @SuppressWarnings("deprecation")
    public static CameraNetwork find(ConnectivityManager cm) {
        CameraNetwork result = null;
        if (cm == null) return null;
        for (Network n : cm.getAllNetworks()) {
            NetworkCapabilities caps = cm.getNetworkCapabilities(n);
            LinkProperties link = cm.getLinkProperties(n);
            if (caps == null || link == null || !caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                    || !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)) continue;
            for (LinkAddress local : link.getLinkAddresses()) {
                if (!(local.getAddress() instanceof Inet4Address) || !local.getAddress().isSiteLocalAddress()) continue;
                if (result != null) return null;
                String gateway = "";
                for (RouteInfo route : link.getRoutes()) {
                    if (route.isDefaultRoute() && route.getGateway() instanceof Inet4Address)
                        gateway = route.getGateway().getHostAddress();
                }
                if (Build.VERSION.SDK_INT >= 30 && gateway.isEmpty() && link.getDhcpServerAddress() != null)
                    gateway = link.getDhcpServerAddress().getHostAddress();
                result = new CameraNetwork(n, local.getAddress().getHostAddress(), gateway,
                        caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED));
            }
        }
        return result;
    }
}
